import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Markdown } from "./Markdown.tsx";

describe("Markdown", () => {
  it("renders headings, emphasis, inline code and fenced code", () => {
    const { container } = render(
      <Markdown
        text={"# Title\n\nSome **bold** and `code`.\n\n```ts\nconst x = 1;\n```\n\n- one\n- two"}
      />,
    );
    expect(screen.getByRole("heading", { name: "Title" })).toBeInTheDocument();
    expect(container.querySelector("strong")?.textContent).toBe("bold");
    expect(container.querySelector("p code")?.textContent).toBe("code");
    expect(container.querySelector("pre code")?.textContent).toBe("const x = 1;");
    expect(container.querySelectorAll("li")).toHaveLength(2);
  });

  it("never renders raw HTML from model output", () => {
    const { container } = render(<Markdown text={'<img src=x onerror="alert(1)">'} />);
    expect(container.querySelector("img")).toBeNull();
    expect(container.textContent).toContain("<img");
  });
});
