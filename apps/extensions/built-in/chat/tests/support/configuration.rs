pub fn configuration() -> nanika_protocol::ExtensionConfiguration {
    let manifest =
        nanika_extension_package::parse_extension_manifest(include_str!("../../manifest.jsonc"))
            .unwrap();
    nanika_protocol::ExtensionConfiguration::new(
        manifest.contributes.configuration.unwrap().defaults()
    )
}
