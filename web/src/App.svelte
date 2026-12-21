<script lang="ts">
  import { read, ROLES, session, type Case, type Overview, type Record, type User } from "./api";
  import Cases, { type Section } from "./Cases.svelte";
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

  function describe({ action, member, role }: Record) {
    if (action === "member_added" && role) return `${member} added as ${ROLES[role].name.toLowerCase()}`;
    if (action === "member_removed") return `${member} removed`;
    return ACTIONS[action] ?? action;
  }

  type View =
    | { state: "checking" | "signed-out" | "unavailable" }
    | { state: "signed-in"; user: User; cases: Case[]; all: Overview[] };

  let view = $state<View>({ state: "checking" });
  let notice = $state("");
  let section = $state<Section>("yours");
  let selectedId = $state("");
  let draft = $state({ reference: "", title: "" });
  let copied = $state(false);
  let sample = $state<string[]>([]);
  let idle: ReturnType<typeof setTimeout>;

  const pick = <T extends Overview>(cases: T[]) =>
    cases.find((item) => item.id === selectedId) ?? cases[0];
  const selected = $derived(
    view.state === "signed-in" && section === "yours" ? pick(view.cases) : undefined,
  );
  /** A case seen from outside, by an administrator. */
  const outside = $derived(
    view.state === "signed-in" && section === "all" ? pick(view.all) : undefined,
  );
  const shown = $derived(selected ?? outside);
  const latest = $derived(selected?.chain.at(-1));
  const hashes = $derived.by(() => {
    if (latest) return selected?.chain.map((record) => record.hash) ?? [];
    if (outside) return Array<string>(6).fill(GENESIS);
    return selected || section === "opening" ? [GENESIS] : sample;
  });

  const day = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });
  const moment = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

  chain(9).then((links) => (sample = links));

  // The API adds this when it refuses a login.
  if (new URLSearchParams(location.search).has("login_failed")) {
    notice = "Sign-in didn't complete. Try again, or contact your administrator if this continues.";
    history.replaceState(null, "", "/");
  }

  session.extended = () => {
    clearTimeout(idle);
    idle = setTimeout(refresh, IDLE_LIMIT);
  };

  async function refresh() {
    try {
      const user = await read<User>("/api/me");
      const cases = user && (await read<Case[]>("/api/cases"));
      const all = user?.administrator ? await read<Overview[]>("/api/administration/cases") : [];
      if (cases && all) {
        view = { state: "signed-in", user, cases, all };
        if (!user.administrator) section = "yours";
        return;
      }
      clearTimeout(idle);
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

  function go(to: Section) {
    section = to;
    copied = false;
  }

  async function changed() {
    copied = false;
    await refresh();
  }

  async function opened(id: string) {
    await refresh();
    selectedId = id;
    draft = { reference: "", title: "" };
    go("all");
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
  {#if shown}
    <div class="heading">
      <h2>{shown.title}</h2>
      <p>
        <span>{shown.reference}</span>
        <span>Opened <time datetime={shown.opened_at}>{day.format(new Date(shown.opened_at))}</time></span>
      </p>
    </div>
  {:else if section === "opening"}
    <div class="heading">
      <h2>{draft.title || "Untitled case"}</h2>
      <p>{draft.reference || "No reference yet"}</p>
    </div>
  {/if}
{/snippet}

{#snippet label(i: number)}
  {#each selected?.chain.slice(i, i + 1) as record}
    <strong>{describe(record)}</strong>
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
  {:else if outside}
    <p>Administrators see who is on a case, not what is in it.</p>
  {:else if section === "opening"}
    <p>The chain starts when you open the case.</p>
  {:else}
    <p>Every record carries the fingerprint of the one before it.</p>
  {/if}
{/snippet}

{#if view.state === "signed-in"}
  <div class="screen">
    <Field {hashes} {heading} {caption} label={selected && label} />
    <Cases
      user={view.user}
      {section}
      cases={section === "all" ? view.all : view.cases}
      selected={shown}
      bind:draft
      {go}
      {select}
      {changed}
      {opened}
      {signOut}
    />
  </div>
{:else}
  <SignIn state={view.state} {notice} retry={refresh} />
{/if}
