# Desktop 3D AI Companion: design

Date: 2026-12-19
Status: draft for approval

Stack (proposed): Tauri 2, React, TypeScript, Three.js (`@react-three/fiber`,
`@react-three/drei`), Tailwind CSS, Zustand, WebSocket adapter.
Existing brain/backend: the Compact Mosaic Rust runtime (`mosaic-cli`, `progress` server).
The companion is `apps/companion/`, a separate Tauri application, excluded from the root
Cargo workspace.

## Intent

The existing AI becomes a living desktop companion: a 3D anime fairy who idles, walks,
reacts, talks and listens on the user's desktop, in the visual language of the reference
image (her) and its floating glass status panel (the interface).

The runtime stays the source of truth. The companion presents and controls it. It does not
reimplement it.

## Goals

- Transparent, borderless, always-on-top, draggable 3D character over the desktop.
- Multi-monitor aware positioning and dragging between screens.
- Animation state machine with smooth transitions (IDLE, THINKING, LISTENING, TALKING,
  WORKING, WALKING, RUNNING, SITTING, SLEEPING, EXCITED, CONFUSED, ERROR).
- Behaviours: look around, follow the cursor when appropriate, sit, sleep, react to events.
- Chat and voice interface integrated with the character, styled like the reference panel.
- Settings: position, animation intensity, voice, theme, connection status.
- Event adapter to the existing backend; idle behaviour never calls the backend.
- Runs on Linux (this machine), architected for Windows and macOS with documented limits.

## Non-goals

- No new AI, reasoning engine, memory backend or LLM orchestration.
- No voice-processing backend; only UI and playback plus existing interfaces.
- No second personality engine: expressions and states are driven by frontend events or
  existing backend events.
- No mobile, no cloud, no multi-user.

## Anti-goals

- The companion must never be a conventional app window by default.
- No mock backend on the production path: if the backend is absent, say "offline".
- No character that ignores the reference identity (palette, hat, wings, dress, ears).
- No hidden shell interpolation in the Tauri commands.
- No claiming cross-platform support without a test on that platform.

## Constraints

- One user, one machine. Any server binds loopback only.
- The four Rust crates keep zero external dependencies; the companion is a separate app.
- `npm` is the package manager (the only one installed).
- No sudo, no system changes.
- Wayland compositors differ: window transparency, always-on-top and click-through are not
  uniformly supported. Handle per platform, degrade honestly.

## Character reference (identity to preserve)

From the attached image: petite fairy girl; long silver-white hair with blue gradient tips;
large blue eyes; pointed elf ears; white top hat with blue bow, gold filigree and a crown
brooch; blue/white Victorian dress with gold trim and ruffles; white gloves with blue cuffs;
white and gold heeled boots with blue gems; translucent iridescent butterfly wings; aqua
crystal pendant. Art direction: luminous, aquatic, Fontaine-like elegance.

## Interface reference

The floating panel: translucent aqua glass, ornate gold frame, crystal emblem, serif
headings, rows of `Label : value` with glowing progress bars (Energy, Memory), a mood line,
and a quoted speech line. The chat and status UI adopt this language: glass panels, gold
hairline borders, aqua glow, serif display type.

## Approaches

### Desktop shell

- **A. Tauri 2 (chosen).** Small binary, the repository already fixes Tauri 2 for desktop
  work, transparent windows supported, Rust side can spawn `mosaic-cli`. Tradeoff: Linux
  transparency and click-through are compositor-dependent and need per-platform code.
- B. Electron. Most mature transparent/always-on-top support, much heavier (Chromium
  bundled), duplicates the stack.
- C. egui / wgpu native. Lightest, but no HTML UI for the chat panel and much more work.

### Character source

- **A. Procedural 3D fairy with a VRM-ready loader (chosen).** Built in Three.js from
  primitives, custom hair cards, shader wings and a group-based skeleton with named joints.
  No asset exists in the workspace, so this is the only option that works now. The renderer
  accepts a VRM/GLB through the same interface, so a real model can replace it later.
- B. VRM/GLB asset only. Best fidelity, blocked: no model asset is available, and I cannot
  produce an anime VRM from an image.
- C. 2.5D layered sprites. Closest to the picture, but not 3D and violates the brief.

### Overlay strategy

- X11: `_NET_WM_WINDOW_TYPE_UTILITY`, override-redirect, ARGB visual, always-on-top.
  Click-through via input shape.
- Wayland: native transparency works under KWin and Hyprland; always-on-top is
  compositor-specific (KWin rule, Hyprland layer-shell). `gtk-layer-shell` where available;
  otherwise a normal window plus documented limits (no global positioning, no forced
  always-on-top on GNOME). GNOME Wayland: no always-on-top for normal windows.
- Windows: `WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`, per-pixel alpha, click-through
  via `WS_EX_TRANSPARENT`.
- macOS: `NSWindow` borderless, `setLevel(.floating)`, `ignoresMouseEvents` for
  click-through, `collectionBehavior` across spaces.

## Decisions (mine, correctable)

- Companion is a new app `apps/companion/`, not part of the harness app; both share the stack.
- Three.js through `@react-three/fiber`, models as R3F components.
- Animation via a clip-driven `AnimationMixer` over named joints, with a cross-fade state
  machine; expressions via morph-like blends (eyebrow, mouth, eye scale).
- Behaviour scheduler runs in a Zustand store with a seeded RNG; intensity 0-1 scales
  frequencies; idle behaviours need no backend.
- Backend adapter: one `CompanionTransport` interface, two implementations: local Tauri
  command spawning `mosaic-cli` (default) and WebSocket to `progress`/future server.
- Persistence: settings and mood in a JSON file under the app config dir (Tauri store).

## Architecture

```
apps/companion/
  src-tauri/            Tauri 2 shell, overlay window setup per platform, CLI adapter
  src/
    main.tsx
    app/                 DesktopOverlay, SettingsInterface, ThemeProvider
    character/           CharacterRenderer, CharacterModel (procedural fairy), rig.ts
    animation/           AnimationController, clips.ts, stateMachine.ts, transitions.ts
    expression/          ExpressionController, expressions.ts
    physics/             PhysicsController (hair, dress sway, follow easing)
    behaviour/           BehaviourScheduler, behaviours.ts (seeded RNG)
    interaction/         InteractionManager (drag, hover, click, click-through)
    chat/                ChatInterface, MessageList, StreamingText, TypingIndicator
    voice/               VoiceInterface, MicButton, Waveform, PlaybackControls, LipSync
    adapter/             EventAdapter, CompanionTransport, tauri.ts, websocket.ts
    state/               Zustand stores: character, conversation, settings, connection
    ui/                  GlassPanel, GoldFrame, CrystalEmblem, StatusBar (reference style)
```

Rendering and application UI are separate: the overlay canvas is its own window surface
(character), the chat/settings panels are HTML layered around it.

## Animation state machine

States: IDLE, THINKING, LISTENING, TALKING, WORKING, WALKING, RUNNING, SITTING, SLEEPING,
EXCITED, CONFUSED, ERROR. Each state has a clip set and a priority. Transitions are
cross-faded (200-400 ms). Data-driven triggers: backend events (thinking/working/talking/
error), interaction events (drag → EXCITED, double-click → SITTING), idle timer → SLEEPING.

Facial expressions: neutral, smile, grin, surprised, confused, sad, focused, sleepy.
Eye tracking: pupils follow the cursor within limits; head yaw/pitch follows at lower gain.
Lip sync: mouth blend driven by the audio analyser amplitude (or a synthetic envelope when
audio is unavailable).

## Behaviour scheduler

Weights and cooldowns per behaviour: look around, wander, approach cursor, sit, sleep,
stretch, wave. Intensity scales cooldowns. Seeded RNG per session. No backend calls.

## Chat and voice UI

- Chat panel styled as the reference glass panel: messages, streaming text, typing
  indicator, shortcuts (Esc close, Enter send, Shift+Enter newline).
- Voice: mic button with listening waveform, speaking indicator, interrupt button, playback
  controls. Lip sync from the analyser.

## Performance

- R3F render loop at display rate; pixel ratio capped at 1.5.
- Idle throttling: 30 fps when IDLE/SLEEPING, full rate when interacting.
- Instanced particles (sparkles/bubbles), shader-based wings (no per-frame geometry).
- No per-frame allocations in the animation path; clips preloaded.

## Testing

- Unit: state machine transitions, behaviour scheduler with a seeded RNG, adapter message
  mapping, expression blending.
- Component: renderer mount, chat streaming, settings persistence.
- Manual on this machine: window transparency, always-on-top, drag, multi-monitor if
  available, click-through.
- No tests can run on Windows or macOS here; documented as untested.

## Cross-platform limitations (documented up front)

- Wayland: global positioning and always-on-top differ per compositor; click-through is
  limited. GNOME Wayland cannot force always-on-top.
- Multi-monitor coordinates differ between X11, Wayland and Windows DPI scaling.
- macOS requires accessibility permissions for global mouse tracking.
- The 3D fidelity is limited by the procedural model: the palette, silhouette and accessories
  follow the reference; the face is stylized, not a portrait match.

## Settled at the builder check (my calls, correctable)

- **Overlay target on this machine.** Hyprland native Wayland first, with the XWayland
  fallback implemented and tested if feasible. Always-on-top on Hyprland uses compositor
  rules; click-through uses the input region where supported. GNOME limits stay documented.
- **One window per monitor.** Character canvas and chat/settings panels are layered HTML in
  the same transparent webview. Separate panel windows are a later change.
- **Cursor position on Wayland.** `hyprctl cursorpos` when the compositor provides it
  (Hyprland here), else eye/head tracking only while the pointer is over the window.
- **Platform code.** Linux implementation now; Windows and macOS overlay code stays behind
  `cfg` stubs with a documented design and limits, never claimed as tested.
- **Input mode.** Interactive by default. Click-through is opt-in from the context menu and
  a global shortcut (Tauri global-shortcut plugin), with a tray icon as the escape hatch.
- **Voice scope.** v1 captures the microphone with the browser WebAudio API (frontend),
  draws the waveform, plays audio, and drives lip sync from the analyser. Speech-to-text and
  text-to-speech go through adapters to the existing `sense --kind hearing|speech` commands
  when the backend is available; offline degrades to typed chat. No new voice backend.

## Open questions for the user

1. **Which existing backend serves the companion's chat?** The workspace has `mosaic-cli
   ask` (numeric methods against a Mind Image), `sense --kind text` (one-shot llama-cli),
   `plan` (task agent), and a configured OpenAI-compatible endpoint, but no streaming
   conversational endpoint. Default proposal: the `CompanionTransport` adapter with two
   implementations, OpenAI-compatible HTTP when configured, else `sense --kind text`
   one-shot, both behind the same interface so streaming is added later without rework.
2. **Should the companion speak through the existing Kokoro speech path in v1**, or is
   typed chat with lip sync on recorded/streamed audio enough?

## Milestones

1. Scaffold `apps/companion` (Tauri 2 + React + Three.js), overlay window, transparent desktop.
2. Procedural fairy model + rig + idle animation.
3. State machine, expressions, eye/head tracking, lip sync.
4. Interactions: drag, hover, menu, click-through toggle.
5. Chat + voice UI with the glass-panel language, adapter to the backend.
6. Settings, persistence, connection status.
7. Multi-monitor positioning and platform fallbacks.
8. Tests, docs, limitations.
