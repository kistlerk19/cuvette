<!-- A fingerprint made of custody records. The white line is the evidence, each ridge is
     one record around it, and a ridge's colour is the person who held the evidence then.
     The hashes are real, so altering a record really does break every one after it. -->
<script lang="ts">
  import { chain } from "./chain";
  import { breaks, EVIDENCE, HOLDERS, ridge, TILT, VIEW } from "./print";

  type Props = { altered: number };
  let { altered = $bindable() }: Props = $props();

  let hashes = $state<string[]>([]);

  $effect(() => {
    const seq = altered;
    chain(HOLDERS.length, seq).then((links) => {
      if (seq === altered) hashes = links;
    });
  });
</script>

<svg class="print" viewBox={VIEW} aria-hidden="true">
  <g transform={TILT}>
    <g class="ridges">
      {#each hashes as hash, seq}
        <path
          class={["ridge", `holder-${HOLDERS[seq]}`, altered >= 0 && seq >= altered && "broken"]}
          d={ridge(seq)}
          stroke-dasharray={breaks(hash)}
        />
      {/each}
      <path class="evidence" d={EVIDENCE} />
    </g>
    <!-- A finger leaves the glass at once, so on a touch screen the damage stays until the
         same ridge is touched again. -->
    <g
      class="touch"
      role="presentation"
      onpointerleave={(event) => event.pointerType === "mouse" && (altered = -1)}
    >
      {#each HOLDERS as _, seq}
        <path
          role="presentation"
          d={ridge(seq)}
          onpointerenter={() => (altered = altered === seq ? -1 : seq)}
        />
      {/each}
    </g>
  </g>
</svg>
