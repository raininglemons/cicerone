import type { Socket } from 'node:net';
import { CiceroneError } from '../errors/CiceroneError.js';
import { AskRequest, QUESTION_MAX } from '../schema/AskRequest.js';
import { ErrorCode } from '../schema/Event.js';

let firstLine: Promise<string> | undefined;

export function watchLifeline(onClosed: () => void, { hasFirstLine = false } = {}): void {
  let isClosed = false;
  const close = () => {
    if (!isClosed) {
      isClosed = true;
      onClosed();
    }
  };
  const stdin = process.stdin;
  // A pipe the app holds open must not keep cicerone alive once the command has finished.
  const unref = () => (stdin as Partial<Socket>).unref?.();
  let pending = hasFirstLine ? '' : undefined;
  let resolveLine: (line: string) => void = () => {};
  if (hasFirstLine) {
    firstLine = new Promise((resolve) => {
      resolveLine = resolve;
    });
  }
  stdin.setEncoding('utf8');
  stdin.on('end', close);
  stdin.on('close', close);
  stdin.on('error', close);
  stdin.on('data', (chunk: string) => {
    if (pending === undefined) {
      return;
    }
    pending += chunk;
    const end = pending.indexOf('\n');
    if (end !== -1) {
      resolveLine(pending.slice(0, end));
      pending = undefined;
      unref();
    }
  });
  if (!hasFirstLine) {
    unref();
  }
}

export async function readQuestion(): Promise<string> {
  const raw = firstLine === undefined ? await readAll() : parseRequest(await firstLine);
  const question = raw.trim();
  if (question === '') {
    throw new CiceroneError(ErrorCode.USAGE, 'the question is empty');
  }
  if (question.length > QUESTION_MAX) {
    throw new CiceroneError(ErrorCode.USAGE, `the question is over ${QUESTION_MAX} characters`);
  }
  return question;
}

function parseRequest(line: string): string {
  let json: unknown;
  try {
    json = JSON.parse(line);
  } catch {
    json = undefined;
  }
  const request = AskRequest.safeParse(json);
  if (!request.success) {
    throw new CiceroneError(
      ErrorCode.USAGE,
      `the first line of stdin must be {"question": "…"} with 1 to ${QUESTION_MAX} characters`
    );
  }
  return request.data.question;
}

async function readAll(): Promise<string> {
  process.stdin.setEncoding('utf8');
  let text = '';
  for await (const chunk of process.stdin) {
    text += String(chunk);
  }
  return text;
}
