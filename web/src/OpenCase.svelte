<script lang="ts">
  import { change, type Person } from "./api";
  import PersonPicker from "./PersonPicker.svelte";

  type Props = {
    draft: { reference: string; title: string };
    opened: (id: string) => Promise<void>;
    cancel: () => void;
  };
  let { draft = $bindable(), opened, cancel }: Props = $props();

  let lead = $state<Person>();
  let problem = $state("");
  let busy = $state(false);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!lead) return;
    busy = true;
    problem = "";
    try {
      const answer = await change<{ id: string }>("POST", "/api/cases", { ...draft, lead: lead.subject });
      if (answer) await opened(answer.id);
    } catch (error) {
      problem = (error as Error).message;
    } finally {
      busy = false;
    }
  }
</script>

<h1>Open a case</h1>
<form class="opening" onsubmit={submit}>
  <div class="input">
    <label for="reference">Reference</label>
    <input id="reference" type="text" autocomplete="off" maxlength="200" bind:value={draft.reference} />
  </div>
  <div class="input">
    <label for="title">Title</label>
    <input id="title" type="text" autocomplete="off" maxlength="200" bind:value={draft.title} />
  </div>
  <PersonPicker label="Lead" bind:person={lead} />
  {#if problem}<p class="notice" role="alert">{problem}</p>{/if}
  <p class="quiet">
    The reference, the title and the lead become the first records of the case, under your name. They
    can't be edited or deleted later.
  </p>
  <button class="primary" disabled={busy || !lead || !draft.reference.trim() || !draft.title.trim()}>
    Open the case
  </button>
  <button type="button" class="text" onclick={cancel}>Cancel</button>
</form>
