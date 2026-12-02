import { z } from 'zod';

export const OrderEdge = z.strictObject({ section: z.string(), after: z.string() });
export type OrderEdge = z.infer<typeof OrderEdge>;

export const OrderEdges = z.strictObject({ reason: z.string(), edges: z.array(OrderEdge) });
export type OrderEdges = z.infer<typeof OrderEdges>;
