//! IDs identify logical objects, not Bevy entities. Recycling policy TBD.
use uoc_kernel::endpoints;

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u32);
    };
}
id_type!(UnitId);
id_type!(HexId);
id_type!(HqId);
id_type!(FactionId);
id_type!(ObjectiveId);
id_type!(SupplyHubId);
id_type!(SupplySourceId);
id_type!(StragglersId);
id_type!(AssetId);
id_type!(ScenarioId);
id_type!(CampaignId);

/// Edge identity is independent of orientation; for a move keep its direction separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HexEdge {
    pub low: HexId,
    pub high: HexId,
}
impl HexEdge {
    pub fn new(a: HexId, b: HexId) -> Option<Self> {
        endpoints::ordered(a.0, b.0).map(|(low, high)| Self {
            low: HexId(low),
            high: HexId(high),
        })
    }
}
