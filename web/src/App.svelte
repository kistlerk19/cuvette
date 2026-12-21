<script lang="ts">
  import { read, type Case, type Record, type User } from "./api";
  import Cases from "./Cases.svelte";
  import { chain, GENESIS } from "./chain";
  import Field from "./Field.svelte";
  import SignIn from "./SignIn.svelte";

  // Just past the server's idle limit, so the check finds the session gone and
  // case data does not stay on an unattended screen.
  const IDLE_LIMIT = 15 * 60_000 + 1_000;

  const ACTIONS: { [action: string]: string } = {
    case_opened: "Case opened",
    evidence_ingested: "Evidence added",
    evidence_rejected: "Evidence refused",
  };

  type View =
    | { state: "checking" | "signed-out" | "unavailable" }
    | { state: "signed-in"; user: User; cases: Case[] };

  let view = $state<View>({ state: "checking" });
  let notice = $state("");
  let selectedId = $state("");
  let copied = $state(false);
  let sample = $state<string[]>([]);
  let idle: ReturnType<typeof setTimeout>;

  const selected = $derived(
    view.state === "signed-in"
      ? (view.cases.find((item) => item.id === selectedId) ?? view.cases[0])
      : undefined,
  );
  const latest = $derived(selected?.chain.at(-1));
  const hashes = $derived(
    selected ? (latest ? selected.chain.map((record) => record.hash) : [GENESIS]) : sample,
  );

  const day = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });
  const moment = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

  chain(9).then((links) => (sample = links));

  // The API adds this when it refuses a login.
  if (new URLSearchParams(location.search).has("login_failed")) {
    notice = "Sign-in didn't complete. Try again, or contact your administrator if this continues.";
    history.replaceState(null, "", "/");
  }

  async function refresh() {
    try {
      const user = await read<User>("/api/me");
      const cases = user && (await read<Case[]>("/api/cases"));
      if (cases) {
        view = { state: "signed-in", user, cases };
        clearTimeout(idle);
        idle = setTimeout(refresh, IDLE_LIMIT);
        return;
      }
      if (view.state === "signed-in") notice = "Your session ended. Sign in to continue.";
      view = { state: "signed-out" };
    } catch {
      view = { state: "unavailable" };
    }
  }

  function select(id: string) {
    selectedId = id;
    copied = false;
    // Where the chain sits below the list, choosing a case should lead to it.
    if (matchMedia("(max-width: 900px)").matches) {
      document.querySelector(".field")?.scrollIntoView({ behavior: "smooth" });
    }
  }

  async function copy(record: Record) {
    await navigator.clipboard.writeText(record.hash);
    copied = true;
  }

  async function signOut() {
    try {
      const response = await fetch("/api/logout", { method: "POST" });
      if (!response.ok) throw new Error(`logout: ${response.status}`);
      const next: { url: string; fields: [string, string][] } | null = await response.json();
      if (!next) {
        view = { state: "signed-out" };
        return;
      }
      // Ends the session at the identity provider too. Otherwise the next person at
      // this workstation could get back in without proving who they are.
      const form = document.createElement("form");
      form.method = "post";
      form.action = next.url;
      for (const [name, value] of next.fields) {
        form.append(Object.assign(document.createElement("input"), { type: "hidden", name, value }));
      }
      document.body.append(form);
      form.submit();
    } catch {
      view = { state: "unavailable" };
    }
  }

  refresh();
</script>

<svelte:document
  onvisibilitychange={() => {
    if (document.visibilityState === "visible") refresh();
  }}
/>

{#snippet heading()}
  {#if selected}
    <div class="heading">
      <h2>{selected.title}</h2>
      <p>
        <span>{selected.reference}</span>
        <span>Opened <time datetime={selected.opened_at}>{day.format(new Date(selected.opened_at))}</time></span>
      </p>
    </div>
  {/if}
{/snippet}

{#snippet label(i: number)}
  {#each selected?.chain.slice(i, i + 1) as record}
    <strong>{ACTIONS[record.action] ?? record.action}</strong>
    <span>{record.actor}</span>
    <time datetime={record.at}>{moment.format(new Date(record.at))}</time>
  {:else}
    <strong>Nothing recorded yet</strong>
  {/each}
{/snippet}

{#snippet caption()}
  {#if selected && latest}
    <p>
      {latest.seq + 1}
      {latest.seq === 0 ? "record" : "records"}. Keep the latest fingerprint outside Vette, and you
      can prove later that nothing before it was changed.
    </p>
    <button onclick={() => copy(latest)}>
      <span aria-live="polite">{copied ? "Copied" : "Copy fingerprint"}</span>
    </button>
  {:else if selected}
    <p>The chain starts with the first piece of evidence.</p>
  {:else}
    <p>Every record carries the fingerprint of the one before it.</p>
  {/if}
{/snippet}

<div class={["screen", view.state === "signed-in" && "working"]}>
  <Field {hashes} {heading} {caption} label={selected && label} />
  {#if view.state === "signed-in"}
    <Cases user={view.user} cases={view.cases} {selected} {select} {signOut} />
  {:else}
    <SignIn state={view.state} {notice} retry={refresh} />
  {/if}
</div>
