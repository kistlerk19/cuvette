<script lang="ts">
  import Mark from "./Mark.svelte";
  import Print from "./Print.svelte";

  type Props = {
    state: "checking" | "signed-out" | "unavailable";
    notice: string;
    retry: () => void;
  };
  let { state: status, notice, retry }: Props = $props();

  let altered = $state(-1);
</script>

<main class="gate">
  <Print bind:altered />
  <div class="card">
    <h1 class="wordmark"><Mark /> Vette</h1>
    {#if status === "unavailable"}
      <p class="notice" role="alert">Vette can't be reached. Check that the service is running.</p>
      <button class="primary" onclick={retry}>Try again</button>
    {:else}
      <p class="lead">See who handled every piece of evidence, and prove that none of it changed.</p>
      {#if notice}<p class="notice" role="alert">{notice}</p>{/if}
      {#if status === "checking"}
        <button class="primary" disabled>Checking your session</button>
      {:else}
        <a class="primary" href="/api/login">Sign in</a>
      {/if}
    {/if}
    <p class="help">You'll use your agency account. Vette never sees your password.</p>
  </div>
  <p class="story">
    {#if altered >= 0}
      <strong>Record {altered + 1} was altered.</strong>
      Its fingerprint changed, and so did every one after it. That is how Vette knows.
    {:else}
      <strong>Every ridge is a custody record.</strong>
      Its colour is who held the evidence. Touch one to see what tampering does.
    {/if}
  </p>
</main>
