import type { BusEvent } from "../shared/protocol.ts";

/**
 * In-process event log with bounded replay. Every event gets a monotonic
 * sequence number so an SSE client can resume with Last-Event-ID.
 */
export class EventBus {
  private events: BusEvent[] = [];
  private next = 1;
  private limit: number;
  private subscribers = new Set<(event: BusEvent) => void>();

  constructor(limit = 1000) {
    this.limit = limit;
  }

  publish(type: string, data: unknown): BusEvent {
    const event: BusEvent = { seq: this.next++, type, data };
    this.events.push(event);
    if (this.events.length > this.limit) this.events.shift();
    for (const subscriber of this.subscribers) subscriber(event);
    return event;
  }

  subscribe(subscriber: (event: BusEvent) => void): () => void {
    this.subscribers.add(subscriber);
    return () => this.subscribers.delete(subscriber);
  }

  replayAfter(seq: number): BusEvent[] {
    return this.events.filter((event) => event.seq > seq);
  }

  lastSeq(): number {
    return this.next - 1;
  }

  subscriberCount(): number {
    return this.subscribers.size;
  }
}
