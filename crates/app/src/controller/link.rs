//! What the controller says, from a thread of its own.
use std::sync::Arc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread::{sleep, spawn};
use std::time::Duration;

use umbra_controller::{Panel, State};
use umbra_core::Module;

use crate::Event;
use crate::devices::Order;

pub const OPEN: &str = "api/open";
pub const CLOSE: &str = "api/close";

pub enum Said {
    Live(Box<State>),
    /// What came out of an order.
    Done(&'static str, Result<(), String>),
}

/// Several messages of the controller become one picture.
const GATHER: Duration = Duration::from_millis(8);
/// Windows announces the controller before it is ready to talk.
const READY: Duration = Duration::from_millis(800);
const TRIES: usize = 3;

fn start(tell: impl Fn(Event) + Send + 'static) -> Arc<Panel> {
    let panel = Arc::new(Panel::new());
    // Room for one: while it is not read, the controller has nothing to add.
    let (ring, rung) = sync_channel(1);
    panel.on_change(Box::new(move || {
        let _ = ring.try_send(());
    }));
    let live = panel.clone();
    spawn(move || {
        for () in rung {
            sleep(GATHER);
            tell(Event::Controller(Said::Live(Box::new(live.state()))));
        }
    });
    panel
}

fn ask(panel: &Panel, order: &Order) -> Result<(), String> {
    let reply = panel.handle("POST", order.path, order.body.to_string().as_bytes());
    match reply.status {
        200 => Ok(()),
        _ => Err(reply.body["error"].as_str().unwrap_or("erro").into()),
    }
}

/// Nothing of the controller is touched before the first order. They are done one at a time.
pub fn serve(orders: Receiver<Order>, tell: impl Fn(Event) + Clone + Send + 'static) {
    let mut panel = None;
    for order in orders {
        let panel = panel.get_or_insert_with(|| start(tell.clone()));
        let mut result = ask(panel, &order);
        for _ in 1..TRIES {
            if order.path != OPEN || result.is_ok() || !umbra_controller::plugged() {
                break;
            }
            sleep(READY);
            result = ask(panel, &order);
        }
        tell(Event::Controller(Said::Done(order.path, result)));
    }
}
