<!-- The people on one case. Whoever may change them can do it here, one person at a time. -->
<script lang="ts">
  import { change, ROLES, type Member, type Overview, type Person, type Role, type User } from "./api";
  import PersonPicker from "./PersonPicker.svelte";
  import RolePicker from "./RolePicker.svelte";

  type Props = { of: Overview; user: User; manage: boolean; changed: () => Promise<void> };
  let { of, user, manage, changed }: Props = $props();

  /** The subject being changed, or "new" while someone is being added. */
  let open = $state("");
  let person = $state<Person>();
  let role = $state<Role>("analyst");
  let problem = $state("");
  let busy = $state(false);

  function edit(member?: Member) {
    open = open === (member?.subject ?? "new") ? "" : (member?.subject ?? "new");
    person = undefined;
    role = member?.role ?? "analyst";
    problem = "";
  }

  async function make(method: string, subject: string, body?: { role: Role }) {
    busy = true;
    problem = "";
    try {
      await change(method, `/api/cases/${of.id}/members/${encodeURIComponent(subject)}`, body);
      open = "";
      await changed();
    } catch (error) {
      problem = (error as Error).message;
    } finally {
      busy = false;
    }
  }
</script>

{#snippet footnote()}
  {#if problem}<p class="notice" role="alert">{problem}</p>{/if}
  <p class="quiet">This adds a permanent record to the case, under your name.</p>
{/snippet}

<section class="members" aria-label="People on this case">
  <ul>
    {#each of.members as member (member.subject)}
      {const self = $derived(member.subject === user.subject)}
      <li>
        {#if manage}
          <button class="member" aria-expanded={open === member.subject} onclick={() => edit(member)}>
            <span>{member.name}{self ? " (you)" : ""}</span>
            <span class="quiet">{ROLES[member.role].name}</span>
          </button>
        {:else}
          <p class="member">
            <span>{member.name}{self ? " (you)" : ""}</span>
            <span class="quiet">{ROLES[member.role].name}</span>
          </p>
        {/if}
        {#if open === member.subject}
          <div class="panel">
            {#if !self}<RolePicker bind:role />{/if}
            {@render footnote()}
            <div class="actions">
              {#if !self}
                <button class="solid" disabled={busy || role === member.role} onclick={() => make("PUT", member.subject, { role })}>
                  Change role
                </button>
              {/if}
              <button class="text danger" disabled={busy} onclick={() => make("DELETE", member.subject)}>
                {self ? "Leave this case" : "Remove from case"}
              </button>
            </div>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
  {#if manage && open !== "new"}
    <button class="text" onclick={() => edit()}>Add someone</button>
  {:else if manage}
    <form
      class="panel"
      onsubmit={(event) => {
        event.preventDefault();
        if (person) make("PUT", person.subject, { role });
      }}
    >
      <PersonPicker label="Who" bind:person exclude={of.members.map((member) => member.subject)} />
      <RolePicker bind:role />
      {@render footnote()}
      <div class="actions">
        <button class="solid" disabled={busy || !person}>Add to case</button>
        <button type="button" class="text" onclick={() => edit()}>Cancel</button>
      </div>
    </form>
  {/if}
</section>
