<!-- The cobalt field. It stays in place through sign-in and work, so one chain turns
     into the next instead of the screen changing. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { bars, HEIGHT, WIDTH } from "./chain";

  type Props = {
    hashes: string[];
    heading?: Snippet;
    label?: Snippet<[number]>;
    caption: Snippet;
  };
  let { hashes, heading, label, caption }: Props = $props();

  // Older records recede; the newest one is the brightest thing on the screen.
  const strength = (age: number) => Math.max(0.2, (1 - age / 9) ** 2);
</script>

<section class={["field", label && "labelled"]}>
  {@render heading?.()}
  <ol aria-hidden={!label}>
    {#each hashes as hash, i (hashes.length - i)}
      <li style:--strength={strength(hashes.length - 1 - i)} style:--delay="{i * 50}ms">
        <svg viewBox="0 0 {WIDTH} {HEIGHT}" preserveAspectRatio="none" aria-hidden="true">
          <path d={bars(hash)} />
        </svg>
        {#if label}<div class="label">{@render label(i)}</div>{/if}
      </li>
    {/each}
  </ol>
  <div class="caption">{@render caption()}</div>
</section>
