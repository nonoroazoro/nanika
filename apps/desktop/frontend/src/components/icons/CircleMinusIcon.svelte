<script lang="ts">
import MorphIcon from "./MorphIcon.svelte";
import { circleMinus } from "./paths";

import type { IconProps } from "../../types/IconProps";

const props: IconProps = $props();
</script>

<MorphIcon icon={circleMinus} {...props} />
