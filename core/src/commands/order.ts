import { CiceroneError } from '../errors/CiceroneError.js';
import { ErrorCode } from '../schema/Event.js';

export function run(): Promise<void> {
  return Promise.reject(
    new CiceroneError(ErrorCode.INTERNAL, 'cicerone order is not implemented yet')
  );
}
