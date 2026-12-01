import { ConnectionManager } from '../net/ConnectionManager';

export class AuthClient {
  constructor(
    private token: string,
    private readonly connections = ConnectionManager.shared()
  ) {}

  async request(path: string) {
    const connection = await this.connections.acquire();
    return connection.send(path, this.token);
  }

  setToken(token: string) {
    this.token = token;
  }
}
