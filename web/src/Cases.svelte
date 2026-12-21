<script lang="ts">
  import type { Case, User } from "./api";
  import Mark from "./Mark.svelte";

  type Props = {
    user: User;
    cases: Case[];
    selected: Case | undefined;
    select: (id: string) => void;
    signOut: () => void;
  };
  let { user, cases, selected, select, signOut }: Props = $props();
</script>

<main class="work">
  <div class="top">
    <div class="brand"><Mark /> Vette</div>
    <span class="user">{user.name}</span>
    <button class="text" onclick={signOut}>Sign out</button>
  </div>

  {#if selected}
    <h1>Your cases</h1>
    <ul class="cases">
      {#each cases as item (item.id)}
        <li>
          <button aria-current={item.id === selected.id} onclick={() => select(item.id)}>
            <span class="title">{item.title}</span>
            <span class="meta"><span>{item.reference}</span> <span class="role">{item.role}</span></span>
          </button>
        </li>
      {/each}
    </ul>
  {:else}
    <h1>No cases yet</h1>
    <p class="lead">Cases appear here as soon as someone adds you to one.</p>
  {/if}

  <p class="limit">You're signed out after 15 minutes without activity.</p>
</main>
