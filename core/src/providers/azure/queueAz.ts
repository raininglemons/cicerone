import { makeQueue } from '../../runners/makeQueue.js';

// az takes a second or more to start and is heavy on memory, so Home runs few at a time.
export const queueAz = makeQueue(4);
