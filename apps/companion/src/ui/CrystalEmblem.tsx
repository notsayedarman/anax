/// The crystal-drop emblem from the reference status panel.
export function CrystalEmblem() {
  return (
    <svg className="crystal-emblem" viewBox="0 0 60 60" aria-hidden="true">
      <defs>
        <linearGradient id="drop" x1="0" y1="0" x2="0" y2="1">
          <stop stopColor="#d8f7ff" />
          <stop offset="1" stopColor="#2f7bff" />
        </linearGradient>
      </defs>
      <circle cx="30" cy="30" r="26" fill="none" stroke="#e8c56a" strokeWidth="1.6" opacity=".85" />
      <circle cx="30" cy="30" r="21" fill="rgba(80,170,255,.14)" stroke="#8fd8ff" strokeWidth="1" />
      <path
        d="M30 12 C 38 24, 43 30, 43 36 A 13 13 0 0 1 17 36 C 17 30, 22 24, 30 12 Z"
        fill="url(#drop)"
        opacity=".95"
      />
      <path d="M30 20 C 34 26, 37 30, 37 35" stroke="#ffffff" strokeOpacity=".7" strokeWidth="1.4" fill="none" />
    </svg>
  );
}
