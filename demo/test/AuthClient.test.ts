import { AuthClient } from '../src/auth/AuthClient';
import { ConnectionManager } from '../src/net/ConnectionManager';

test('requests through the shared connection', async () => {
  const client = new AuthClient('token');
  await client.request('/me');
  ConnectionManager.shared().dispose();
});
