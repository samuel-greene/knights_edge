use bevy::prelude::*;

pub fn setup_ui(
    mut commands: Commands,
    asset_server: Res<AssetServer>
) {
    commands.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            justify_content: JustifyContent::Start,  // horizontal center
            align_items: AlignItems::FlexEnd,          // push to bottom
            padding: UiRect::all(Val::Px(12.0)),    // small margin off the edge
            ..default()
        },
        BackgroundColor::DEFAULT,
        children![( // bottom bar
            Node {
                width: Val::Px(250.),
                ..default()
            },

            ImageNode::new(asset_server.load("ui/status_bar.png"))
        )]
    ));
}