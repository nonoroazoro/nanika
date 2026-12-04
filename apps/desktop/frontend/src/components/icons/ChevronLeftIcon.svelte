<script lang="ts">
import MorphIcon from "./MorphIcon.svelte";
import { chevronLeft } from "./paths";

import type { IconProps } from "../../types/IconProps";

const props: IconProps = $props();
</script>

<MorphIcon icon={chevronLeft} {...props} />
