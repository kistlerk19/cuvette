<script lang="ts">
  import { read, type Person } from "./api";

  type Props = { label: string; person: Person | undefined; exclude?: string[] };
  let { label, person = $bindable(), exclude = [] }: Props = $props();

  const id = $props.id();
  let query = $state("");
  let found = $state<Person[]>();
  let asked = 0;

  async function search() {
    const mine = ++asked;
    const people = await read<Person[]>(`/api/people?q=${encodeURIComponent(query)}`).catch(() => null);
    // Answers can arrive out of order; only the last question counts.
    if (mine === asked) found = people?.filter((one) => !exclude.includes(one.subject)) ?? [];
  }
</script>

<div class="input">
  <label for={id}>{label}</label>
  {#if person}
    <p class="picked">
      <span>{person.name} <span class="quiet">{person.username}</span></span>
      <button type="button" class="text" onclick={() => (person = undefined)}>Change</button>
    </p>
  {:else}
    <input {id} type="text" autocomplete="off" placeholder="Name or username" bind:value={query} oninput={search} onfocus={search} />
    {#if found}
      <ul class="found" aria-label="People found">
        {#each found as one (one.subject)}
          <li>
            <button type="button" onclick={() => (person = one)}>
              {one.name} <span class="quiet">{one.username}</span>
            </button>
          </li>
        {:else}
          <li class="quiet">No one to add. People appear here after they first sign in to Vette.</li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>
