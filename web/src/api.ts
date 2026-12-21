export type User = { subject: string; name: string };

export type Record = { seq: number; hash: string; action: string; actor: string; at: string };

export type Case = {
  id: string;
  reference: string;
  title: string;
  role: string;
  opened_at: string;
  /** Newest custody records, oldest first. */
  chain: Record[];
};

/** Null means the session has ended. Anything else unexpected throws. */
export async function read<T>(path: string): Promise<T | null> {
  const response = await fetch(path);
  if (response.status === 401) return null;
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return response.json();
}
