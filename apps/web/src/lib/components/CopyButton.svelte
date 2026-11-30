<script lang="ts">
  import { Button } from '#lib/components/ui/button'

  let { text, label = 'Copy' }: { text: string; label?: string } = $props()
  let copied = $state(false)

  async function copy() {
    try {
      await navigator.clipboard.writeText(text)
      copied = true
      setTimeout(() => (copied = false), 1500)
    } catch {
      // Clipboard blocked (insecure context or denied): the text stays selectable.
      copied = false
    }
  }
</script>

<Button variant="outline" size="sm" onclick={copy} aria-live="polite">
  {copied ? 'Copied' : label}
</Button>
