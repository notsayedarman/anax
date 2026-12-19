import type { ReactNode } from "react";
import { GoldFrame } from "./GoldFrame";
import "./ui.css";

/// Translucent aqua glass panel with ornate gold hairlines, the reference's
/// interface language.
export function GlassPanel({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <section className="glass-panel" aria-label={title ?? "panel"}>
      <GoldFrame />
      {title && <h2 className="glass-title">{title}</h2>}
      <div className="glass-body">{children}</div>
    </section>
  );
}
