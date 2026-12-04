<script lang="ts">
import MorphIcon from "./MorphIcon.svelte";
import { logOut } from "./paths";

import type { IconProps } from "../../types/IconProps";

const props: IconProps = $props();
</script>

<MorphIcon icon={logOut} {...props} />
