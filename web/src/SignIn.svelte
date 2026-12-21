<script lang="ts">
  import Mark from "./Mark.svelte";

  type Props = {
    state: "checking" | "signed-out" | "unavailable";
    notice: string;
    retry: () => void;
  };
  let { state, notice, retry }: Props = $props();
</script>

<main class="gate">
  <div class="brand"><Mark /></div>
  <div class="form">
    <h1 class="wordmark">Vette</h1>
    {#if state === "unavailable"}
      <p class="notice" role="alert">Vette can't be reached. Check that the service is running.</p>
      <button class="primary" onclick={retry}>Try again</button>
    {:else}
      <p class="lead">See who handled every piece of evidence, and prove that none of it changed.</p>
      {#if notice}<p class="notice" role="alert">{notice}</p>{/if}
      {#if state === "checking"}
        <button class="primary" disabled>Checking your session</button>
      {:else}
        <a class="primary" href="/api/login">Sign in</a>
      {/if}
    {/if}
  </div>
  <p class="help">You'll use your agency account. Vette never sees your password.</p>
</main>
