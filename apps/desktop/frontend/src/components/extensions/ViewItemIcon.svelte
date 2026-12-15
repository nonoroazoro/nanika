<script lang="ts">
import CachedFileIcon from "./CachedFileIcon.svelte";
import ExtensionIcon from "./ExtensionIcon.svelte";
import SemanticContentIcon from "./SemanticContentIcon.svelte";

import type { Snippet } from "svelte";
import type { ViewItemIcon } from "../../generated/ViewItemIcon";

const {
    icon,
    extensionId = "",
    resourceOrigin = "",
    fallback
}: {
    icon: ViewItemIcon | null | undefined;
    extensionId?: string;
    resourceOrigin?: string;
    fallback?: Snippet;
} = $props();

const canResolvePackage = $derived(
    Boolean(icon && typeof icon === "object" && "package" in icon && extensionId && resourceOrigin)
);
const canResolveNative = $derived(
    Boolean(icon && typeof icon === "object" && "native" in icon && extensionId && resourceOrigin)
);
</script>

{#if typeof icon === "string"}
    <SemanticContentIcon kind={icon} />
{:else if icon && "package" in icon && canResolvePackage}
    <ExtensionIcon src={`${resourceOrigin}/${extensionId}/package/${icon.package.path}`} {fallback} />
{:else if icon && "native" in icon && canResolveNative}
    <CachedFileIcon reference={icon.native} {resourceOrigin} {extensionId} />
{:else if fallback}
    {@render fallback()}
{/if}
