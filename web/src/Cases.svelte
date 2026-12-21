<script lang="ts">
  import { ROLES, type Case, type Overview, type User } from "./api";
  import Mark from "./Mark.svelte";
  import Members from "./Members.svelte";
  import OpenCase from "./OpenCase.svelte";

  export type Section = "yours" | "all" | "opening";

  type Props = {
    user: User;
    section: Section;
    cases: (Case | Overview)[];
    selected: Case | Overview | undefined;
    draft: { reference: string; title: string };
    go: (section: Section) => void;
    select: (id: string) => void;
    changed: () => Promise<void>;
    opened: (id: string) => Promise<void>;
    signOut: () => void;
  };
  let {
    user,
    section,
    cases,
    selected,
    draft = $bindable(),
    go,
    select,
    changed,
    opened,
    signOut,
  }: Props = $props();
</script>

<main class="work">
  <div class="top">
    <div class="brand"><Mark /> Vette</div>
    <span class="user">{user.name}</span>
    <button class="text" onclick={signOut}>Sign out</button>
  </div>

  {#if section === "opening"}
    <OpenCase bind:draft {opened} cancel={() => go("all")} />
  {:else}
    <h1>{section === "all" ? "All cases" : selected ? "Your cases" : "No cases yet"}</h1>
    {#if user.administrator}
      <nav class="sections" aria-label="Cases">
        <button class="text" aria-current={section === "yours"} onclick={() => go("yours")}>Yours</button>
        <button class="text" aria-current={section === "all"} onclick={() => go("all")}>All</button>
        <button class="solid" onclick={() => go("opening")}>Open a case</button>
      </nav>
    {/if}
    {#if selected}
      <ul class="cases">
        {#each cases as item (item.id)}
          {const current = $derived(item.id === selected.id)}
          <li>
            <button class="case" aria-current={current} onclick={() => select(item.id)}>
              <span class="title">{item.title}</span>
              <span class="meta">
                <span>{item.reference}</span>
                {#if "role" in item}<span>{ROLES[item.role].name}</span>{/if}
              </span>
            </button>
            {#if current}
              <Members
                of={item}
                {user}
                {changed}
                manage={section === "all" || ("role" in item && item.role === "lead")}
              />
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="lead">
        {section === "all"
          ? "Open the first one."
          : "Cases appear here as soon as someone adds you to one."}
      </p>
    {/if}
  {/if}

  <p class="limit">You're signed out after 15 minutes without activity.</p>
</main>
