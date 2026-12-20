import { describe, expect, it } from "vitest";
import { EventBus } from "./event-bus.ts";

describe("EventBus", () => {
  it("numbers events and replays after a sequence", () => {
    const bus = new EventBus(3);
    bus.publish("a", 1);
    bus.publish("b", 2);
    expect(bus.lastSeq()).toBe(2);
    expect(bus.replayAfter(0).map((e) => e.type)).toEqual(["a", "b"]);
    expect(bus.replayAfter(1).map((e) => e.type)).toEqual(["b"]);
    expect(bus.replayAfter(2)).toEqual([]);
  });

  it("keeps only the newest events in the replay buffer", () => {
    const bus = new EventBus(2);
    bus.publish("a", 1);
    bus.publish("b", 2);
    bus.publish("c", 3);
    expect(bus.replayAfter(0).map((e) => e.type)).toEqual(["b", "c"]);
  });

  it("delivers live events and stops after unsubscribe", () => {
    const bus = new EventBus();
    const seen: string[] = [];
    const off = bus.subscribe((e) => seen.push(e.type));
    bus.publish("x", null);
    off();
    bus.publish("y", null);
    expect(seen).toEqual(["x"]);
    expect(bus.subscriberCount()).toBe(0);
  });
});
