"""Settings model: defaults, validation, profiles saved in data/mouse.json."""
import copy
import json
from pathlib import Path

from . import protocol, vendor

DATA_FILE = Path(__file__).resolve().parents[2] / "data" / "mouse.json"
COLORS = ("#ff0000", "#00ff00", "#0000ff", "#ffff00", "#00ffff", "#ff00ff", "#ff4000", "#ffffff")

DEFAULTS = {
    "polling": 1000, "debounce": 8, "sleep": 10, "deep_sleep": 10,
    "ripple": True, "angle_snap": False,
    "dpi": {"active": 1, "stages": [
        {"dpi": dpi, "on": i < 6, "color": COLORS[i]}
        for i, dpi in enumerate((800, 1600, 2400, 3200, 8000, 25000, 25000, 25000))
    ]},
    "buttons": [{"action": a} for a in protocol.BUTTON_DEFAULTS],
    "macros": [],
}


def reports(settings):
    """Every packet these settings need, in sending order. Raises on invalid input."""
    dpi = settings["dpi"]
    out = {
        "dpi": protocol.dpi_report(dpi["stages"], int(dpi["active"]), settings["angle_snap"], settings["ripple"]),
        "power": protocol.power_report(float(settings["sleep"]), int(settings["deep_sleep"]), int(settings["debounce"])),
        "polling": protocol.polling_report(int(settings["polling"])),
        "buttons": protocol.buttons_report(settings["buttons"]),
    }
    macros = {m["id"]: m for m in settings["macros"]}
    for index, button in enumerate(settings["buttons"]):
        if button["action"] == "macro":
            macro = macros.get(button.get("macro"))
            if macro is None:
                raise ValueError("a button points to a macro that does not exist")
            out["macro%d" % (index + 1)] = protocol.macro_report(
                index + 1, macro["mode"], macro.get("repeat", 1), macro["events"])
    return out


class Store:
    def __init__(self, path=DATA_FILE):
        self.path = path
        try:
            self.data = json.loads(path.read_text(encoding="utf-8"))
            self.data["profiles"][self.data["active"]]["settings"]
        except (OSError, ValueError, LookupError, TypeError):
            self.data = self._first_run()

    def _first_run(self):
        imported = vendor.read_settings()
        settings = imported or copy.deepcopy(DEFAULTS)
        # What the original program saved is what the mouse already has.
        applied = {k: v.hex() for k, v in reports(settings).items()} if imported else {}
        return {
            "profiles": [{"name": "Meu perfil", "settings": settings}],
            "active": 0,
            "applied": applied,
            "applied_settings": copy.deepcopy(imported),
            "color": "white",
        }

    def save(self):
        self.path.parent.mkdir(exist_ok=True)
        temp = self.path.with_suffix(".tmp")
        temp.write_text(json.dumps(self.data, indent=1, ensure_ascii=False), encoding="utf-8")
        temp.replace(self.path)

    @property
    def current(self):
        return self.data["profiles"][self.data["active"]]

    def profile_action(self, op, index=None, name=None, settings=None):
        profiles = self.data["profiles"]
        if op == "select" and 0 <= index < len(profiles):
            self.data["active"] = index
        elif op == "create":
            settings = settings or copy.deepcopy(self.current["settings"])
            reports(settings)  # reject broken imports
            profiles.append({"name": str(name or "Novo perfil")[:40], "settings": settings})
            self.data["active"] = len(profiles) - 1
        elif op == "rename" and name:
            self.current["name"] = str(name)[:40]
        elif op == "delete" and len(profiles) > 1:
            profiles.pop(self.data["active"])
            self.data["active"] = 0
        else:
            raise ValueError("invalid profile operation")
        self.save()
