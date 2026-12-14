<script lang="ts">
  import { store } from './lib/store.svelte'
  import Connect from './components/Connect.svelte'
  import Dashboard from './components/Dashboard.svelte'
  import Toasts from './components/Toasts.svelte'
  import Modal from './components/Modal.svelte'
</script>

{#if store.connected}
  <Dashboard />
{:else}
  <Connect />
{/if}

<Toasts />

{#if store.output}
  <Modal title={store.output.title} onclose={() => (store.output = null)}>
    <pre class="output">{store.output.text}</pre>
  </Modal>
{/if}
