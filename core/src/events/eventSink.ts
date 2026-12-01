import { Event, EventKind } from '../schema/Event.js';

export enum SinkMode {
  EVENTS = 'events',
  HUMAN = 'human'
}

export type Emit = (event: Event) => void;

export function eventSink(mode: SinkMode): Emit {
  if (mode === SinkMode.EVENTS) {
    return (event) => {
      process.stdout.write(`${JSON.stringify(Event.parse(event))}\n`);
    };
  }
  return (event) => {
    // Answer text is output, not a log, and stderr must never carry source text.
    if (event.kind === EventKind.TEXT) {
      process.stdout.write(event.text);
      return;
    }
    process.stderr.write(`${humanLine(event)}\n`);
  };
}

function humanLine(event: Exclude<Event, { kind: EventKind.TEXT }>): string {
  switch (event.kind) {
    case EventKind.PROGRESS:
      return `${event.stage}: ${event.message}`;
    case EventKind.ACTIVITY:
      return `  ${event.text}`;
    case EventKind.WARNING:
      return `warning: ${event.message}`;
    case EventKind.DONE:
      return `done: ${event.reviewUrl ?? event.guideDir}`;
    case EventKind.ERROR:
      return `error: ${event.message}`;
  }
}
