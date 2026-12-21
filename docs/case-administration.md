# Case administration

Opening cases and managing members, with every change recorded. This is step 1 of the
[roadmap](roadmap.md), agreed and built in December 2026.

## The idea

A custody record is the only way to change who is on a case. The API never writes to
`cases` or `case_members`. It appends a record saying "Lee was added as lead", and the
database makes the change as part of accepting that record. If the record is refused, so
is the change. Access cannot change without a trace, whatever the API does.

## Who may do what

| | Administrator | Lead | Analyst, reviewer, auditor | Not on the case |
|---|---|---|---|---|
| Open a case | Yes | No | No | No |
| Add or remove members | Any case | Own case | No | No |
| See reference, title and members | Every case | Own case | Own case | No |
| See custody records and evidence | No | Own case | Own case | No |

- Nobody can add themselves. An administrator who needs to see a case has to be added by
  its lead or by another administrator.
- A case always has a lead. It is opened with one, and the last one cannot leave.
- Leads may add other leads. A lead who leaves loses access at once.
- A role change is a removal and an addition in one transaction.

Administrators are listed in the database and appointed on the server, never through the
API: `vette-api administrator add <username>`, run by whoever holds the database password.

## Records

Two new actions join the three in `crates/vette-core/src/ledger.rs`:

| Action | Fields |
|---|---|
| `member_added` | `subject`, `name`, `role` |
| `member_removed` | `subject` |

- `actor` is the signed-in person's subject, and the database refuses a record signed
  with anyone else's. The interface shows names.
- `name` is stored as it was that day, so a record still makes sense years later.
- Records are permanent. A mistyped title stays, and a member's name cannot be erased. The
  form for opening a case says so before the final click.

For a case opened in the browser, Postgres holds the ledger, with the same bytes and
hashes the CLI would write. Cases made with the CLI stay separate directories. Step 2,
evidence through the browser, has to decide how the two meet.

## Database

Migration `0003` adds:

- `people`: subject, username and name, updated at each sign-in. Someone can be added to a
  case only after they have signed in once, because that is when Vette learns their subject.
- `administrators`: the API can ask whether the signed-in person is one. It cannot read or
  change the list.
- Triggers on `custody_events` that open the case, change the member, and check at commit
  that a lead remains.
- A check that the name in a record is the one that person signed in with.
- Policies that tie `actor` to the signed-in person, and limit administrators who are not
  members to these three actions.
- `custody_head(case)`: the last number and hash, for people who must extend a chain they
  are not allowed to read.

`check_custody_link` now runs with the owner's rights. It used to see only what the writer
may see, which made an administrator's second record look like a broken chain.

## API

| Request | Does |
|---|---|
| `GET /api/me` | Says who is signed in, and whether they are an administrator |
| `GET /api/cases` | Own cases, with the people on each and the newest records |
| `POST /api/cases` | Opens a case with its reference, title and first lead |
| `GET /api/administration/cases` | Every case, without custody records |
| `PUT /api/cases/{id}/members/{subject}` | Adds someone, or changes their role |
| `DELETE /api/cases/{id}/members/{subject}` | Removes someone |
| `GET /api/people?q=` | Finds people by name or username, for leads and administrators |

`Record::new` in `vette-core` builds each record from the previous hash. The CLI's own ledger
uses it too, so there is still a single implementation of the format. People who write to a
case at once take turns: each holds a lock on that case until its transaction ends.

## Interface

- **On a case:** the people on it, with their roles. Leads can also add someone, change a
  role or remove someone. Each change appears in the chain straight away, as "Rita Osei
  added as reviewer".
- **For administrators:** "Open a case", and a list of all cases that shows who is on each
  one and nothing from inside it.
- **Before a change:** one sentence saying what will be recorded, permanently, and under
  whose name.

## What this changes in the threat model

Before this, a compromised API could not grant access. Now it can, by posing as an
administrator or a lead. It still has to leave a permanent record, but that record names an
innocent person.

The gain for an attacker is small, because a compromised API can already read every case by
posing as its members. What is new is access that outlasts the break-in, for someone who
can also sign in at the identity provider. Signed checkpoints do not close this.
Records signed with the person's own smart card would.

## Decisions

**1. Administration runs in the same API.** This accepts the risk above. The alternative was
a separate site with its own host name, process, database role and login. It would need its
own host name, because browsers send Vette's cookies to the whole host and the main API
would see the administrator's. Leads would have to go there too: if they manage members in
the main API, the separation protects nothing.

**2. New actions belong to `v1`.** The formula and the shape of a record stay the same, and
every existing ledger verifies exactly as before. Copies of `vette` older than this change
refuse a ledger that contains the new actions, which is right: a verifier should not vouch
for a record it cannot read. The alternative was a `v2` that differed only in its label.

## Not included

Closing or renaming cases, bulk changes, reading administrators from the identity
provider, moving CLI cases into the database, and exporting a ledger from it.
