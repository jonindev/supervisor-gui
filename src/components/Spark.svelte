<script lang="ts">
  let { data, max = undefined, color = 'var(--accent)', height = 28 }: {
    data: number[]; max?: number; color?: string; height?: number
  } = $props()
  const W = 120
  const pts = $derived.by(() => {
    if (data.length < 2) return ''
    const m = max ?? Math.max(1e-9, ...data)
    const step = W / (data.length - 1)
    return data.map((v, i) => `${(i * step).toFixed(1)},${(height - 2 - (Math.min(v, m) / m) * (height - 4)).toFixed(1)}`).join(' ')
  })
</script>

<svg viewBox="0 0 {W} {height}" preserveAspectRatio="none" style="height:{height}px" aria-hidden="true">
  {#if pts}
    <polygon points="0,{height} {pts} {W},{height}" fill={color} opacity="0.14" />
    <polyline points={pts} fill="none" stroke={color} stroke-width="1.5" vector-effect="non-scaling-stroke" />
  {/if}
</svg>

<style>
  svg { width: 100%; display: block; }
</style>
