import { beforeEach, describe, expect, it, vi } from "vitest";
import { useOverlay, type WindowApi } from "./drag";

function fakeApi(): WindowApi {
  return {
    setClickThrough: vi.fn(async () => {}),
    setAlwaysOnTop: vi.fn(async () => {}),
    startDragging: vi.fn(async () => {}),
  };
}

describe("overlay store", () => {
  beforeEach(() => {
    useOverlay.setState({ clickThrough: false, alwaysOnTop: true, api: null });
  });

  it("toggles click-through through the bound api", async () => {
    const api = fakeApi();
    useOverlay.getState().bind(api);
    await useOverlay.getState().toggleClickThrough();
    expect(api.setClickThrough).toHaveBeenCalledWith(true);
    expect(useOverlay.getState().clickThrough).toBe(true);
    await useOverlay.getState().toggleClickThrough();
    expect(api.setClickThrough).toHaveBeenCalledWith(false);
    expect(useOverlay.getState().clickThrough).toBe(false);
  });

  it("does nothing without a bound api", async () => {
    await useOverlay.getState().toggleClickThrough();
    expect(useOverlay.getState().clickThrough).toBe(false);
  });

  it("toggles always-on-top", async () => {
    const api = fakeApi();
    useOverlay.getState().bind(api);
    await useOverlay.getState().toggleAlwaysOnTop();
    expect(api.setAlwaysOnTop).toHaveBeenCalledWith(false);
    expect(useOverlay.getState().alwaysOnTop).toBe(false);
  });
});
