const manifest = await Bun.file(new URL("../package.json", import.meta.url)).json() as {
    engines: { bun: string; };
};
if (!Bun.semver.satisfies(Bun.version, manifest.engines.bun))
{
    throw new Error(`Expected bun ${manifest.engines.bun}; found bun@${Bun.version}.`);
}
