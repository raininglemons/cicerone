export type Connection = {
  closed: boolean;
  send(path: string, token: string): Promise<unknown>;
  on(event: 'close', listener: () => void): void;
  close(): void;
};

export async function openConnection(endpoint: string): Promise<Connection> {
  const socket = await dial(endpoint);
  return socket;
}

declare function dial(endpoint: string): Promise<Connection>;
