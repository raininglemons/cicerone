import type { AuthClient } from './AuthClient';

export async function refreshToken(client: AuthClient, fetchToken: () => Promise<string>) {
  const token = await fetchToken();
  client.setToken(token);
  client.close();
  await client.request('/session');
}
