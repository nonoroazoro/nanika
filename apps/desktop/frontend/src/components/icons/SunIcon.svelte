<script lang="ts">
import MorphIcon from "./MorphIcon.svelte";
import { sun } from "./paths";

import type { IconProps } from "../../types/IconProps";

const props: IconProps = $props();
</script>

<MorphIcon icon={sun} {...props} />
