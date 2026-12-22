<script>
  export let query;
</script>

<div class="gap-2">
  <input id="search" bind:value={query} placeholder="Search" class="w-64" />
  {#if query}
    <button id="go" on:click={submit}><span>{query}</span></button>
  {:else}
    <span>Enter a destination</span>
  {/if}
</div>
