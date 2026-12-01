import { openConnection, type Connection } from '../net/openConnection';

export class AuthClient {
  private connection?: Connection;
  private retries = 0;

  constructor(
    private readonly endpoint: string,
    private token: string
  ) {}

  async request(path: string) {
    if (!this.connection || this.connection.closed) {
      this.connection = await openConnection(this.endpoint);
      this.connection.on('close', () => this.reconnect());
    }
    return this.connection.send(path, this.token);
  }

  setToken(token: string) {
    this.token = token;
  }

  private async reconnect() {
    if (this.retries > 3) {
      return;
    }
    this.retries += 1;
    this.connection = await openConnection(this.endpoint);
  }

  close() {
    this.connection?.close();
  }
}
