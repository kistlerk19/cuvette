<script lang="ts">
  import { ROLES, type Role } from "./api";

  let { role = $bindable() }: { role: Role } = $props();
  const id = $props.id();
</script>

<fieldset class="roles">
  <legend>Role</legend>
  <div>
    {#each Object.entries(ROLES) as [value, { name }]}
      <label><input type="radio" name={id} {value} bind:group={role} />{name}</label>
    {/each}
  </div>
  <p class="quiet">{ROLES[role].may}</p>
</fieldset>
