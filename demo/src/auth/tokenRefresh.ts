import type { AuthClient } from './AuthClient';

export async function refreshToken(client: AuthClient, fetchToken: () => Promise<string>) {
  client.setToken(await fetchToken());
}
