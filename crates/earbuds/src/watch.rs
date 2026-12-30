//! What Windows knows about a Bluetooth device. It calls back when that changes, and nothing is asked in between.
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of_val;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};

use umbra_core::Notify;
use windows_sys::Win32::Devices::DeviceQuery::*;
use windows_sys::Win32::Devices::Properties::*;
use windows_sys::Win32::Foundation::DEVPROPKEY;
use windows_sys::core::GUID;

use crate::State;

/// Two properties Windows keeps and shows in its own settings, but its headers leave out.
const CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
    pid: 15,
};
const BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

/// A device is several for Windows: itself, and one for each service, such as the sound.
type Nodes = HashMap<String, State>;

struct Shared {
    name: &'static str,
    nodes: Mutex<Nodes>,
    notify: OnceLock<Notify>,
}

/// The battery stays written after the device leaves, when it means nothing.
fn whole(nodes: &Nodes) -> State {
    let connected = nodes.values().any(|node| node.connected);
    let battery = nodes.values().find_map(|node| node.battery).filter(|_| connected);
    State { connected, battery }
}

fn same(a: &DEVPROPKEY, b: &DEVPROPKEY) -> bool {
    let parts = |key: &DEVPROPKEY| (key.fmtid.data1, key.fmtid.data2, key.fmtid.data3, key.fmtid.data4, key.pid);
    parts(a) == parts(b)
}

fn find(properties: &[DEVPROPERTY], key: DEVPROPKEY) -> Option<&DEVPROPERTY> {
    properties.iter().find(|property| same(&property.CompKey.Key, &key))
}

/// The first byte is all there is in both properties. `None` if Windows has no value.
fn byte(property: &DEVPROPERTY, kind: DEVPROPTYPE) -> Option<u8> {
    let filled = property.Type == kind && property.BufferSize > 0 && !property.Buffer.is_null();
    filled.then(|| unsafe { *property.Buffer.cast::<u8>() })
}

unsafe fn text(mut at: *const u16) -> String {
    let mut all = Vec::new();
    unsafe {
        while !at.is_null() && *at != 0 {
            all.push(*at);
            at = at.add(1);
        }
    }
    String::from_utf16_lossy(&all)
}

unsafe extern "system" fn heard(_: HDEVQUERY, context: *const c_void, news: *const DEV_QUERY_RESULT_ACTION_DATA) {
    let (shared, news) = unsafe { (&*context.cast::<Shared>(), &*news) };
    if news.Action == DevQueryResultStateChange {
        return;
    }
    let object = unsafe { news.Data.DeviceObject };
    let id = unsafe { text(object.pszObjectId) };
    let properties = match object.pProperties.is_null() {
        true => &[][..],
        false => unsafe { std::slice::from_raw_parts(object.pProperties, object.cPropertyCount as usize) },
    };
    {
        let mut nodes = shared.nodes.lock().unwrap();
        let before = whole(&nodes);
        if news.Action == DevQueryResultRemove {
            nodes.remove(&id);
        } else {
            let name = find(properties, DEVPKEY_Device_FriendlyName).filter(|name| name.Type == DEVPROP_TYPE_STRING);
            if name.is_some_and(|name| unsafe { text(name.Buffer.cast()) }.starts_with(shared.name)) {
                nodes.entry(id.clone()).or_default();
            }
            // Everything else on Bluetooth also comes here.
            let Some(node) = nodes.get_mut(&id) else { return };
            if let Some(property) = find(properties, CONNECTED) {
                node.connected = byte(property, DEVPROP_TYPE_BOOLEAN).is_some_and(|value| value != 0);
            }
            if let Some(property) = find(properties, BATTERY) {
                node.battery = byte(property, DEVPROP_TYPE_BYTE).filter(|level| *level <= 100);
            }
        }
        if whole(&nodes) == before {
            return;
        }
    }
    // The lock is free again, so whoever is told can ask for the state.
    shared.notify.get().iter().for_each(|notify| notify());
}

/// Follows the devices whose name starts like this, until it is dropped.
pub struct Watch {
    shared: Box<Shared>,
    query: HDEVQUERY,
}

// The handle only names the query, and Windows takes it from any thread.
unsafe impl Send for Watch {}
unsafe impl Sync for Watch {}

impl Watch {
    pub fn new(name: &'static str) -> Self {
        let shared = Box::new(Shared {
            name,
            nodes: Mutex::default(),
            notify: OnceLock::new(),
        });
        let mut query = null_mut();
        let asked = |key| DEVPROPCOMPKEY {
            Key: key,
            Store: DEVPROP_STORE_SYSTEM,
            LocaleName: null(),
        };
        let wanted = [asked(DEVPKEY_Device_FriendlyName), asked(CONNECTED), asked(BATTERY)];
        // The names cannot be compared here: most are kept as a recipe, and only put together when asked for.
        let mut bluetooth: Vec<u16> = "BTHENUM\0".encode_utf16().collect();
        let paired = DEVPROP_FILTER_EXPRESSION {
            Operator: DEVPROP_OPERATOR_EQUALS_IGNORE_CASE,
            Property: DEVPROPERTY {
                CompKey: asked(DEVPKEY_Device_EnumeratorName),
                Type: DEVPROP_TYPE_STRING,
                BufferSize: size_of_val(&bluetooth[..]) as u32,
                Buffer: bluetooth.as_mut_ptr().cast(),
            },
        };
        // If it fails, the device just stays as not connected.
        unsafe {
            DevCreateObjectQuery(
                DevObjectTypeDevice,
                (DevQueryFlagUpdateResults | DevQueryFlagLocalize) as u32,
                wanted.len() as u32,
                wanted.as_ptr(),
                1,
                &paired,
                Some(heard),
                (&raw const *shared).cast(),
                &mut query,
            )
        };
        Self { shared, query }
    }

    pub fn on_change(&self, notify: Notify) {
        let _ = self.shared.notify.set(notify);
    }

    pub fn state(&self) -> State {
        whole(&self.shared.nodes.lock().unwrap())
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if !self.query.is_null() {
            // Waits for a running call to finish, so `shared` is never used after this.
            unsafe { DevCloseObjectQuery(self.query) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(nodes: &[(bool, Option<u8>)]) -> (bool, Option<u8>) {
        let nodes = nodes.iter().enumerate();
        let state = whole(
            &nodes
                .map(|(i, &(connected, battery))| (i.to_string(), State { connected, battery }))
                .collect(),
        );
        (state.connected, state.battery)
    }

    #[test]
    fn one_node_says_who_is_connected_and_another_the_battery() {
        assert_eq!(seen(&[]), (false, None));
        assert_eq!(seen(&[(true, None), (false, Some(60)), (false, None)]), (true, Some(60)));
        assert_eq!(seen(&[(true, None), (false, None)]), (true, None));
    }

    #[test]
    fn an_old_battery_is_not_shown() {
        assert_eq!(seen(&[(false, None), (false, Some(60))]), (false, None));
    }

    #[test]
    fn a_property_without_a_value_is_nothing() {
        let mut value = 60u8;
        let mut property = DEVPROPERTY {
            Type: DEVPROP_TYPE_BYTE,
            BufferSize: 1,
            Buffer: (&raw mut value).cast(),
            ..Default::default()
        };
        assert_eq!(byte(&property, DEVPROP_TYPE_BYTE), Some(60));
        assert_eq!(byte(&property, DEVPROP_TYPE_BOOLEAN), None);
        property.BufferSize = 0;
        assert_eq!(byte(&property, DEVPROP_TYPE_BYTE), None);
    }
}
