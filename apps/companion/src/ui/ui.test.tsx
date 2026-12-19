import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { GlassPanel } from "./GlassPanel";
import { StatusBar } from "./StatusBar";

describe("glass ui", () => {
  it("renders the panel title and a labelled status bar", () => {
    render(
      <GlassPanel title="System Status">
        <StatusBar label="Energy" value={100} />
      </GlassPanel>,
    );
    expect(screen.getByText("System Status")).toBeTruthy();
    expect(screen.getByText("Energy")).toBeTruthy();
    const bar = screen.getByRole("progressbar");
    expect(bar.getAttribute("aria-valuenow")).toBe("100");
    expect(bar.getAttribute("aria-label")).toBe("Energy");
  });

  it("clamps the displayed percentage", () => {
    render(<StatusBar label="Memory" value={49} max={100} />);
    expect(screen.getByText("49%")).toBeTruthy();
  });

  it("clamps out-of-range values for display and ARIA", () => {
    const { rerender } = render(<StatusBar label="Over" value={150} max={100} />);
    expect(screen.getByText("100%")).toBeTruthy();
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("100");
    rerender(<StatusBar label="Under" value={-5} max={100} />);
    expect(screen.getByText("0%")).toBeTruthy();
    expect(screen.getByRole("progressbar").getAttribute("aria-valuenow")).toBe("0");
  });
});
