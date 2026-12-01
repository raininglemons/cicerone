import { AuthClient } from '../src/auth/AuthClient';

test('opens a connection on first request', async () => {
  const client = new AuthClient('wss://example.test', 'token');
  await client.request('/me');
  client.close();
});
