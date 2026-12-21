# Vette

All work in this repository follows the mandatory policy below. It was written for
Ansible operations; its rules on secrets, authorization, records and stop conditions
apply here in full, and the playbook rules apply if Ansible is added.

@ansible-agent-security-guidelines.md

Coding guidelines for all changes. Where they differ from the policy above, the policy
wins.

@coding-guidelines.md

## Project specifics

- Layout and commands: README.md. Stack and boundaries: docs/architecture.md.
- Run `just check` before calling a change finished, and `just check-fips` as well after
  any dependency change.
- Never use real evidence or case data in tests, examples, logs or commits. Make
  synthetic files.
- Local secrets live only in `deploy/secrets/`, which git ignores. The agent never reads
  or prints them.
- Never edit the `v1` custody format or an applied migration. Add a new version or a new
  migration.
- When a change closes or opens a security gap, update docs/threat-model.md with it.
- Finish each change with the completion report template (section 8), leaving out fields
  that only apply to Ansible runs.
