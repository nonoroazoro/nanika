<script lang="ts">
import { markdownUrl } from "../../markdown/url";
import MessageImage from "./MessageImage.svelte";
const { src, alt, title }: { src: string; alt: string; title?: string | null; } = $props();
const url = $derived(markdownUrl(src, true));
</script>
<MessageImage source={url} {alt} {title} unavailable={!url} />
