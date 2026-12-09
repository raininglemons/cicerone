// az takes a second or more to start and is heavy on memory, so Home runs few at a time.
const MAX_RUNNING = 4;
let running = 0;
const waiting: (() => void)[] = [];

export async function queueAz<T>(call: () => Promise<T>): Promise<T> {
  if (running < MAX_RUNNING) {
    running += 1;
  } else {
    await new Promise<void>((resolve) => waiting.push(resolve));
  }
  try {
    return await call();
  } finally {
    const next = waiting.shift();
    if (next) {
      next();
    } else {
      running -= 1;
    }
  }
}
