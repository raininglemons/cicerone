export async function reconnectLoop(open: () => Promise<void>, attempts = 5) {
  for (let attempt = 0; attempt < attempts; attempt += 1) {
    try {
      await open();
      return;
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 2 ** attempt * 100));
    }
  }
  throw new Error('could not reconnect');
}
