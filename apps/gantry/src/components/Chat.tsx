import { useEffect, useRef, useState } from "react";
import type { AgentPart, PermissionRequest } from "../../shared/protocol.ts";
import { Markdown } from "./Markdown.tsx";

function ToolCall(props: { part: Extract<AgentPart, { type: "tool_call" }> }) {
  return (
    <div className="tool tool--call">
      <div className="tool__head">
        <strong>{props.part.tool}</strong>
        <span className={`badge badge--${props.part.class}`}>{props.part.class}</span>
      </div>
      <pre>{JSON.stringify(props.part.args, null, 2)}</pre>
    </div>
  );
}

function ToolResult(props: { part: Extract<AgentPart, { type: "tool_result" }> }) {
  return (
    <div className={props.part.ok ? "tool tool--ok" : "tool tool--fail"}>
      <div className="tool__head">
        <strong>{props.part.tool}</strong>
        <span>{props.part.ok ? "ok" : "failed"}</span>
      </div>
      <pre>{props.part.output.slice(0, 4000)}</pre>
    </div>
  );
}

function Part({ part }: { part: AgentPart }) {
  switch (part.type) {
    case "user":
      return <div className="message message--user">{part.text}</div>;
    case "text":
      return (
        <div className="message message--assistant">
          <Markdown text={part.text} />
        </div>
      );
    case "reasoning":
      return (
        <details className="message message--reasoning">
          <summary>reasoning</summary>
          <pre>{part.text}</pre>
        </details>
      );
    case "tool_call":
      return <ToolCall part={part} />;
    case "tool_result":
      return <ToolResult part={part} />;
    case "permission_denied":
      return <p className="notice">Permission denied for {part.tool}.</p>;
    case "error":
      return <p className="error">{part.message}</p>;
  }
}

export function Transcript({ parts }: { parts: AgentPart[] }) {
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => {
    end.current?.scrollIntoView?.({ behavior: "smooth" });
  }, [parts.length]);
  return (
    <div className="transcript" role="log" aria-live="polite" aria-label="Conversation">
      {parts.length === 0 ? (
        <p className="muted">Start a session and ask the runtime something.</p>
      ) : null}
      {parts.map((part, index) => (
        <Part key={index} part={part} />
      ))}
      <div ref={end} />
    </div>
  );
}

export function Composer(props: {
  onSend: (text: string) => void;
  busy: boolean;
  disabled: boolean;
}) {
  const [text, setText] = useState("");
  const send = () => {
    if (!text.trim() || props.busy) return;
    props.onSend(text);
    setText("");
  };
  return (
    <form
      className="composer"
      onSubmit={(event) => {
        event.preventDefault();
        send();
      }}
    >
      <textarea
        id="composer-input"
        value={text}
        rows={2}
        placeholder="Ask the runtime, or describe a task..."
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && !event.shiftKey) {
            event.preventDefault();
            send();
          }
        }}
      />
      <button type="submit" disabled={props.disabled || props.busy || !text.trim()}>
        {props.busy ? "working" : "send"}
      </button>
    </form>
  );
}

export function PermissionDialog(props: {
  request: PermissionRequest;
  onDecide: (id: string, decision: "allow" | "deny", allowSession?: boolean) => void;
}) {
  return (
    <div className="overlay" role="dialog" aria-modal="true" aria-label="Permission request">
      <div className="dialog">
        <h2>Allow {props.request.tool}?</h2>
        <p>
          Action class: <strong>{props.request.class}</strong>
        </p>
        <pre>{JSON.stringify(props.request.args, null, 2)}</pre>
        <div className="dialog__buttons">
          <button onClick={() => props.onDecide(props.request.id, "deny")}>Deny</button>
          <button className="primary" onClick={() => props.onDecide(props.request.id, "allow")}>
            Allow once
          </button>
          {props.request.class !== "irreversible" ? (
            <button onClick={() => props.onDecide(props.request.id, "allow", true)}>
              Allow for session
            </button>
          ) : null}
        </div>
      </div>
    </div>
  );
}
