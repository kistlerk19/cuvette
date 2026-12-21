export type Role = "lead" | "analyst" | "reviewer" | "auditor";

export const ROLES: { [role in Role]: { name: string; may: string } } = {
  lead: { name: "Lead", may: "Runs the case and decides who is on it." },
  analyst: { name: "Analyst", may: "Reads the case and can add evidence." },
  reviewer: { name: "Reviewer", may: "Reads the case. Can't add evidence." },
  auditor: { name: "Auditor", may: "Reads the case. Can't add evidence." },
};

export type User = { subject: string; name: string; administrator: boolean };

export type Person = { subject: string; username: string; name: string };

export type Member = { subject: string; name: string; role: Role };

export type Record = {
  seq: number;
  hash: string;
  action: string;
  actor: string;
  at: string;
  /** Whom a membership record is about, and the role it gave them. */
  member: string | null;
  role: Role | null;
};

/** All that an administrator sees of a case they are not on. */
export type Overview = {
  id: string;
  reference: string;
  title: string;
  opened_at: string;
  members: Member[];
};

export type Case = Overview & {
  role: Role;
  /** Newest custody records, oldest first. */
  chain: Record[];
};

/** Called after every answer that kept the session alive. */
export const session = { extended: () => {} };

/** Null means the session has ended. Anything else unexpected throws. */
export async function read<T>(path: string): Promise<T | null> {
  const response = await fetch(path);
  if (response.status === 401) return null;
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  session.extended();
  return response.json();
}

const REFUSALS: { [code: string]: string } = {
  forbidden: "You can't make this change. Your role may have changed.",
  reference_taken: "Another case already has this reference.",
  already_member: "They already have this role.",
  last_lead: "A case needs a lead. Make someone else a lead first.",
  not_found: "This has changed in the meantime. Reload the page to see how it is now.",
  unknown_person: "They have to sign in to Vette once before they can be added.",
  bad_text: "Use between 1 and 200 characters for the reference and the title.",
};

/** Throws an error whose message is meant for the person who asked. */
export async function change<T>(method: string, path: string, body?: unknown): Promise<T | null> {
  const unsure = "Vette didn't answer. Check the case before you try again.";
  let response: Response;
  try {
    response = await fetch(path, {
      method,
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
  } catch {
    throw new Error(unsure);
  }
  if (response.status === 401) throw new Error("Your session ended. Sign in again.");
  const answer = await response.json().catch(() => null);
  if (!response.ok) throw new Error(REFUSALS[answer?.error] ?? unsure);
  session.extended();
  return answer;
}
