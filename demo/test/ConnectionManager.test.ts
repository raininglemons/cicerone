import { ConnectionManager } from '../src/net/ConnectionManager';

test('shared() returns one instance', () => {
  expect(ConnectionManager.shared()).toBe(ConnectionManager.shared());
});

test('concurrent acquire() opens one connection', async () => {
  const manager = ConnectionManager.shared();
  const [a, b] = await Promise.all([manager.acquire(), manager.acquire()]);
  expect(a).toBe(b);
  manager.dispose();
});
