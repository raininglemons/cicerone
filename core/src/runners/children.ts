import type { ChildProcess } from 'node:child_process';
import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';

const notImplemented = (): CiceroneError =>
  new CiceroneError(ErrorCode.INTERNAL, 'child process tracking is not implemented yet');

export const track: (child: ChildProcess) => void = () => {
  throw notImplemented();
};

export function terminateAll(): Promise<void> {
  return Promise.reject(notImplemented());
}
