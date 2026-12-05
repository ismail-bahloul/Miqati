import assert from "node:assert/strict";
import { test } from "node:test";

test("settings save without a city and ignore outdated location selections", async (t) => {
  const elements = new Map();
  function element(id) {
    if (!elements.has(id)) {
      const listeners = new Map();
      elements.set(id, {
        _value: "",
        get value() { return this._value; },
        set value(value) { this._value = String(value); },
        options: [],
        classList: { add() {}, remove() {}, toggle() {}, contains() { return true; } },
        setAttribute() {},
        appendChild(option) { this.options.push(option); },
        addEventListener(type, listener) { listeners.set(type, listener); },
        fire(type, event = {}) { return listeners.get(type)({ target: this, ...event }); },
      });
    }
    return elements.get(id);
  }

  const pending = new Map();
  const saved = [];
  const timers = new Map();
  let timerId = 0;
  async function flushTimers() {
    for (const [id, run] of timers) {
      timers.delete(id);
      await run();
    }
  }

  // Drive the real form handlers with a tiny city database and controlled IPC.
  const cities = {
    tz: ["Europe/Paris", "Africa/Casablanca"],
    cities: [
      ["Paris", "FR", 48.85, 2.35, 0],
      ["Casablanca", "MA", 33.57, -7.59, 1],
    ],
  };
  t.mock.method(globalThis, "fetch", async () => ({ json: async () => cities }));
  t.mock.method(globalThis, "setTimeout", (run) => {
    timers.set(++timerId, run);
    return timerId;
  });
  t.mock.method(globalThis, "clearTimeout", (id) => timers.delete(id));
  globalThis.document = {
    getElementById: element,
    querySelector: element,
    createElement: () => element(Symbol()),
    body: {},
    documentElement: {},
  };
  globalThis.window = {
    __TAURI__: {
      core: {
        async invoke(command, args) {
          switch (command) {
            case "get_config":
              return { language: "fr", method: 12, school: 0, high_lat_rule: 2, offline_mode: false };
            case "app_version":
              throw new Error("Version lookup disabled in this test");
            case "method_for_country":
              return new Promise((resolve) => pending.set(args.cc, resolve));
            case "set_config":
              saved.push(args.cfg);
              return;
            default:
              assert.fail(`Unexpected command: ${command}`);
          }
        },
      },
      event: { listen: async () => {} },
      window: {},
    },
  };

  await import("./settings.js");
  await new Promise((resolve) => setImmediate(resolve));

  element("language").value = "ar";
  element("language").fire("change");
  element("offline-mode").checked = true;
  element("offline-mode").fire("change");
  element("#settings-form").fire("change");
  await flushTimers();
  assert.equal(saved.at(-1).coordinates, null);
  assert.equal(saved.at(-1).offline_mode, true);
  assert.equal(saved.at(-1).language, "ar");

  const city = element("city");
  for (const name of ["Paris", "Casablanca"]) {
    city.value = name;
    city.fire("input");
    city.fire("keydown", { key: "Enter", preventDefault() {} });
  }
  pending.get("MA")(21);
  await new Promise((resolve) => setImmediate(resolve));
  pending.get("FR")(12);
  await new Promise((resolve) => setImmediate(resolve));
  await flushTimers();

  assert.equal(saved.at(-1).city, "Casablanca");
  assert.deepEqual(saved.at(-1).coordinates, { lat: 33.57, lon: -7.59 });
  assert.equal(saved.at(-1).timezone, "Africa/Casablanca");
  assert.equal(saved.at(-1).method, 21);
});

test("settings window height respects the screen and the content", async () => {
  // The module below ran once in the previous test; the import is cached, so
  // this only grabs the pure helper exported alongside the form handlers.
  const { settingsWindowHeight } = await import("./settings.js");
  assert.equal(settingsWindowHeight(354.25, 900), 355); // round the content up
  assert.equal(settingsWindowHeight(800, 700), 684); // 700 − 16 px margin
  assert.equal(settingsWindowHeight(120, 900), 300); // never below the minimum
  assert.equal(settingsWindowHeight(500, 2000), 500); // fit the content
  assert.equal(settingsWindowHeight(900, 2000), 740); // never above the cap
  assert.equal(settingsWindowHeight(500, 280), 300); // tiny screen -> minimum
  assert.equal(settingsWindowHeight(500, NaN), 500); // unknown monitor -> content
});
