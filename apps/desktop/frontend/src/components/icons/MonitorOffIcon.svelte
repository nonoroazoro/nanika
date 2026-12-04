<script lang="ts">
import MorphIcon from "./MorphIcon.svelte";
import { monitorOff } from "./paths";

import type { IconProps } from "../../types/IconProps";

const props: IconProps = $props();
</script>

<MorphIcon icon={monitorOff} {...props} />
