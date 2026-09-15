use bevy::prelude::*;

#[derive(Component, Default)]
pub struct Equipment {
    pub main_hand: Option<Entity>,
    pub off_hand: Option<Entity>,
    pub tunic: Option<Entity>
}