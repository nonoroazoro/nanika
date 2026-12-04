<script lang="ts">
import MorphIcon from "./MorphIcon.svelte";
import { plus } from "./paths";

import type { IconProps } from "../../types/IconProps";

const props: IconProps = $props();
</script>

<MorphIcon icon={plus} {...props} />
