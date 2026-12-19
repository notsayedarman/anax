import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { create } from "zustand";

/// The window operations the overlay needs. Injected so the store is testable
/// without a Tauri runtime.
export interface WindowApi {
  setClickThrough(enable: boolean): Promise<void>;
  setAlwaysOnTop(enable: boolean): Promise<void>;
  startDragging(): Promise<void>;
}

export const tauriWindowApi: WindowApi = {
  setClickThrough: (enable) => invoke("set_click_through", { enable }),
  setAlwaysOnTop: (enable) => invoke("set_always_on_top", { enable }),
  startDragging: () => getCurrentWindow().startDragging(),
};

interface OverlayState {
  clickThrough: boolean;
  alwaysOnTop: boolean;
  api: WindowApi | null;
  bind(api: WindowApi): void;
  toggleClickThrough(): Promise<void>;
  toggleAlwaysOnTop(): Promise<void>;
}

export const useOverlay = create<OverlayState>((set, get) => ({
  clickThrough: false,
  alwaysOnTop: true,
  api: null,
  bind: (api) => set({ api }),
  toggleClickThrough: async () => {
    const { api, clickThrough } = get();
    if (!api) return;
    const next = !clickThrough;
    await api.setClickThrough(next);
    set({ clickThrough: next });
  },
  toggleAlwaysOnTop: async () => {
    const { api, alwaysOnTop } = get();
    if (!api) return;
    const next = !alwaysOnTop;
    await api.setAlwaysOnTop(next);
    set({ alwaysOnTop: next });
  },
}));

export async function startWindowDrag(api?: WindowApi | null): Promise<void> {
  const bound = api ?? useOverlay.getState().api;
  if (bound) await bound.startDragging();
}
