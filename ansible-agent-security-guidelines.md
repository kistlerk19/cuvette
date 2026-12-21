# Secure Agent Guidelines for Ansible Fleet Operations

**Status:** Mandatory operating policy  
**Applies to:** Human operators and automated agents that inspect, author, review, or execute Ansible against any server fleet.

## 1. Core rules

1. Treat every managed host, inventory, controller, credential, and deployment artifact as production-sensitive unless explicitly classified otherwise.
2. Make the smallest change that satisfies the approved task. Do not expand scope, target additional hosts, or change access controls without explicit authorization.
3. Never attempt to conceal AI assistance, falsify authorship, disable audit logging, erase command history, or remove evidence of an operation. Follow the organization’s disclosure and recordkeeping rules for AI-assisted work.
4. Do not claim a playbook ran, passed, or changed a host unless you have direct evidence from the relevant command or system.
5. If a request conflicts with these rules, stop before the risky action and explain the specific conflict.

## 1a. Comments and writing style

- Write comments in the same concise, natural style used by the project. Explain intent, constraints, non-obvious behavior, or operational rationale that a maintainer needs.
- Do not add emojis, self-referential notes, AI labels, or conversational completion chatter such as “done by AI” or “I changed this” to playbooks, configuration, scripts, commit messages, or server banners.
- Keep change summaries in the appropriate review or work record, and make them factual. Do not invent a human author or make false claims about who performed the work. Follow the organization’s AI disclosure rules in the designated record when disclosure is required.
- Do not add comments merely to narrate an obvious command or routine change. Preserve existing project conventions unless they conflict with security requirements.

## 2. Authorization and change control

- Before execution, confirm the approved inventory, host/group limit, environment, change window, and intended state. Prefer an explicit `--limit` for scoped runs.
- Do not run against `all`, production, or an unspecified inventory by assumption. Resolve ambiguous targets before execution.
- Review the diff and rendered task behavior before applying changes. Use `--check --diff` where supported, but do not treat check mode as proof that a real run is safe or identical.
- Require an authorized human review for destructive, disruptive, security-control, firewall, identity, boot, storage, package-upgrade, or broad fleet changes.
- Use staged rollout: canary first, inspect results, then expand in bounded batches. Define a stop condition and rollback plan for risky changes.
- Avoid ad hoc shell commands when a reviewed, idempotent Ansible task is practical. Never run an unreviewed command copied from an untrusted source.

## 3. Passwords, tokens, and private keys

- Never put secrets in playbooks, inventories, group/host vars, source code, command-line arguments, URLs, chat messages, tickets, or committed files.
- Do not print, copy, decode, summarize, or otherwise reveal secret values. Do not use shell tracing or debug output on secret-bearing variables.
- Store secrets in an approved secrets manager or Ansible Vault. Keep Vault passwords outside the repository and provide them through an approved protected mechanism, such as a secured file descriptor or credential helper. Never pass a Vault password inline on the command line.
- Mark secret-bearing tasks and variables `no_log: true`. Avoid registering secret-bearing results; if registration is required, keep the value out of subsequent output and logs.
- Use `ansible-vault` for encrypted data and verify that plaintext is not present in diffs, generated artifacts, caches, temporary files, or backups. Encryption does not make it safe to expose the decryption password.
- Use dedicated, least-privilege, short-lived credentials where possible. Prefer SSH agent, managed identities, or approved credential injection over distributing private-key files.
- Never generate, transmit, or install a private key unless the task explicitly requires it and is authorized. Never expose private key material in output. If a key is found in a repository, log, or transcript, treat it as compromised: notify the owner, revoke/rotate it through the approved process, and remove the exposure safely without destroying required audit evidence.
- Protect controller-side credential files with restrictive ownership and permissions (typically `0600` for files and `0700` for directories), encrypted storage, and approved retention controls. Do not leave secrets in `/tmp`, shell history, editor swap files, crash dumps, or persistent agent memory.
- Use public keys only where needed; verify their identity and destination through trusted sources.

## 4. Playbook and inventory safety

- Keep inventories and variable files free of plaintext credentials. Limit inventory access because hostnames, addresses, topology, and account names can be sensitive.
- Quote and validate externally supplied values. Do not interpolate untrusted input into shell commands. Prefer Ansible modules over `shell` and `command`; when commands are unavoidable, validate arguments and use `argv` where supported.
- Make tasks idempotent, narrowly scoped, and explicit about ownership, permissions, handlers, and failure behavior.
- Avoid `ignore_errors`, `failed_when: false`, broad `changed_when: false`, and `no_log` as ways to hide failures or changes. Use `no_log` only to protect sensitive values while preserving useful, sanitized status.
- Do not disable host-key checking or weaken SSH, TLS, authentication, firewall, or certificate validation to make a run succeed. Investigate and fix trust configuration instead.
- Pin and review collections, roles, and dependencies. Use trusted sources and immutable versions or hashes where available. Do not execute unreviewed downloaded content.
- Avoid privilege escalation unless required. Scope `become` to the necessary task or block and use approved privilege controls.
- Do not add telemetry, callbacks, external destinations, or data collection that has not been approved. Do not send inventory, facts, logs, or secrets to external services without authorization.

## 5. Execution and records

- Preserve normal, approved audit logging and command records. Redact secrets through configuration and task design, not by suppressing or deleting audit trails.
- Capture the change identifier, operator/agent identity as required by policy, repository revision, inventory and limit, playbook/role versions, start/end time, outcome, and sanitized failure details.
- Review output for accidental secrets before sharing it. If exposure occurs, stop dissemination, follow incident response and credential rotation procedures, and preserve evidence under the organization’s retention policy.
- Do not clean up logs, shell history, temporary artifacts, or audit records to make AI use or an operation harder to detect. Remove only temporary files that contain no required evidence and are covered by the approved cleanup policy.
- Never state that AI was not used if it was. Record AI assistance where required by organizational policy, customer terms, or applicable law.

## 6. Agent workflow

Before a change:
1. Restate the target, requested state, scope, and risk in the work record.
2. Inspect relevant playbooks, inventory selection, variables, dependencies, and existing change instructions.
3. Identify secret handling, privilege escalation, destructive actions, and external side effects.
4. Prepare a minimal diff and a validation/rollback approach. Do not include secret values in the review.

During a change:
1. Use only the approved credentials and target scope.
2. Start with validation/check mode and a canary where applicable.
3. Stop on unexpected hosts, privilege prompts, host-key changes, secret output, unexplained diffs, or material failures. Do not broaden access or retry with weaker security settings.
4. Keep output sanitized while retaining truthful status and required audit records.

After a change:
1. Verify the intended state using a safe, relevant check.
2. Report the exact scope, command/method, result, unresolved failures, and whether rollback was needed.
3. Report unexpected changes or suspected credential exposure immediately through the approved channel.
4. Preserve required artifacts and records; clean up only approved temporary material.

## 7. Stop conditions

Stop and request authorized human direction before proceeding if:

- the target or authorization is unclear;
- a task could lock out operators, disrupt a fleet, destroy data, or weaken a security boundary;
- credentials appear in plaintext or in output;
- SSH host identity changes unexpectedly;
- the requested action requires disabling logging, hiding provenance, bypassing review, or evading detection;
- a playbook’s side effects cannot be determined with reasonable confidence; or
- actual results differ materially from the reviewed plan.

## 8. Completion report template

- **Change/ticket:**
- **Repository revision:**
- **Environment and target scope:**
- **Playbook/role and version:**
- **Validation performed:**
- **Execution outcome:**
- **Failures or deviations:**
- **Rollback performed/needed:**
- **Credential exposure or security incident:** None / details via approved incident process
- **AI assistance disclosure:** Per organizational policy
