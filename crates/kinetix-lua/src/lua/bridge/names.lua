-- Generated from the C++ of Canary (GPL-2.0). Do not edit by hand.
-- What scripts may call there, by class. `_G` holds the plain functions.
return {
	Action = [[
aid allowFarUse blockWalls checkFloor id onUse position register uid
]],
	Bank = [[
balance credit debit deposit hasBalance transfer transferToGuild withdraw
]],
	BatchUpdate = [[
add delete
]],
	Charm = [[
castSound category chance damageType description effect impactSound messageCancel
messageServerLog name percentage points type
]],
	Combat = [[
addCondition execute setArea setCallback setFormula setOrigin setParameter
]],
	Condition = [[
addDamage clone delete getEndTime getIcons getId getSubId getTicks getType setFormula
setOutfit setParameter setTicks
]],
	Container = [[
addItem addItemEx getCapacity getContentDescription getCorpseOwner getEmptySlots getItem
getItemCountById getItemHoldingCount getItems getMaxCapacity getSize hasItem registerReward
removeAllItems removeItemById sortItems
]],
	Creature = [[
addCondition addHealth attachEffectById canSee canSeeCreature changeSpeed clearIcons
detachEffectById getAttachedEffects getBaseSpeed getCondition getDamageMap getDescription
getDirection getEvents getFollowCreature getHealth getIcon getIcons getId getLight
getMaster getMaxHealth getName getOutfit getParent getPathTo getPosition getShader getSkull
getSpeed getSummons getTarget getTile getTypeName getZoneType getZones hasBeenSummoned
hasCondition isCreature isDirectionLocked isHealthHidden isImmune isInGhostMode
isMoveLocked isRemoved move registerEvent reload remove removeCondition removeIcon say
setDirection setDirectionLocked setDropLoot setFollowCreature setHealth setHiddenHealth
setIcon setLight setMaster setMaxHealth setMoveLocked setOutfit setShader setSkillLoss
setSkull setSpeed setTarget teleportTo unregisterEvent
]],
	CreatureEvent = [[
onAdvance onDeath onExtendedOpcode onHealthChange onKill onLogin onLogout onManaChange
onModalWindow onPrepareDeath onTextEdit onThink register type
]],
	EventCallback = [[
register type
]],
	EventsScheduler = [[
getEventSBossLoot getEventSExp getEventSLoot getEventSSkill getSpawnMonsterSchedule
]],
	Game = [[
addInfluencedMonster cancelCharacterAuction createBestiaryCharm createContainer createItem
createItemClassification createMonster createMonsterType createNpc createNpcType
createSoulPitMonster createTile generateNpc getAchievementInfoById getAchievementInfoByName
getAchievements getBestiaryCharm getBestiaryList getBoostedBoss getBoostedCreature
getClientVersion getDummies getEventCallbacks getExperienceForLevel getFiendishMonsters
getGameState getHouses getInfluencedMonsters getLadderIds getMonsterCount getMonsterSpawns
getMonsterTypeByName getMonsterTypes getMonstersByBestiaryStars getMonstersByRace
getNormalizedGuildName getNormalizedPlayerName getNpcCount getOfflinePlayer getPlayerCount
getPlayers getPublicAchievements getPvpWorldType getRaids getReturnMessage
getSecretAchievements getSoulCoreItems getSpectators getTalkActions getTowns getWorldType
hasDistanceEffect hasEffect loadMap loadMapChunk makeFiendishMonster
processCharacterAuctions registerAchievement reload removeFiendishMonster
removeInfluencedMonster setGameState setRespawnAreas setWorldType startRaid
]],
	GlobalEvent = [[
interval onPeriodChange onRecord onSave onShutdown onStartup onThink onTime register time
type
]],
	Group = [[
getAccess getFlags getId getMaxDepotItems getMaxVipEntries getName hasFlag
]],
	Guild = [[
addRank getBankBalance getId getMembersOnline getMotd getName getRankById getRankByLevel
setBankBalance setMotd
]],
	House = [[
canEditAccessList getAccessList getBedCount getBeds getDoorCount getDoorIdByPosition
getDoors getExitPosition getId getItems getName getOwnerGuid getPrice getRent getTileCount
getTiles getTown hasItemOnTile hasNewOwnership isInvited kickPlayer setAccessList
setHouseOwner setNewOwnerGuid startTrade
]],
	Imbuement = [[
getBase getCategory getCombatType getElementDamage getId getItems getName isPremium
]],
	Item = [[
actor canBeMoved canReceiveAutoCarpet clone decay getActionId getArticle getAttribute
getCharges getClassification getContainer getCount getCustomAttribute getDescription
getFluidType getId getImbuement getImbuementSlot getName getOwnerId getOwnerName getParent
getPluralName getPosition getShader getSubType getTier getTile getTopParent getUniqueId
getWeight hasAttribute hasOwner hasProperty hasShader isContainer isInsideDepot isItem
isOwner moveTo moveToSlot remove removeAttribute removeCustomAttribute serializeAttributes
setActionId setAttribute setCustomAttribute setDuration setExpertPvpFieldContext setOwner
setShader setTier split transform
]],
	ItemClassification = [[
addTier
]],
	ItemType = [[
getAmmoType getArmor getArticle getAttack getBaseSpeed getCapacity getCharges getDecayId
getDecayTime getDefense getDescription getDestroyId getElementDamage getElementType
getElementalBond getExtraDefense getFluidSource getHitChance getId getImbuementSlot getName
getPluralName getRequiredLevel getShootRange getShowDuration getSlotPosition getSpeed
getStackSize getTransformDeEquipId getTransformEquipId getType getVocationString
getWeaponType getWeight getWrapableTo hasSubType isBlocking isContainer isCorpse isDoor
isFluidContainer isGroundTile isKey isMagicField isMovable isMultiUse isPickupable isPodium
isQuiver isReadable isRune isStackable isStowable isWeapon isWritable
]],
	KV = [[
get keys remove scoped set
]],
	Loot = [[
addChildLoot setActionId setArmor setArticle setAttack setChance setDefense setExtraDefense
setHitChance setId setIdFromName setMaxCount setMinCount setNameItem setShootRange
setSubType setText setUnique
]],
	ModalWindow = [[
addButton addChoice getButtonCount getChoiceCount getDefaultEnterButton
getDefaultEscapeButton getId getMessage getTitle hasPriority sendToPlayer
setDefaultEnterButton setDefaultEscapeButton setMessage setPriority setTitle
]],
	Monster = [[
addAttackSpell addDefense addDefenseSpell addFriend addReflectElement addTarget
changeTargetDistance clearFiendishStatus configureForgeSystem criticalChance criticalDamage
getDefense getForgeStack getFriendCount getFriendList getMonsterForgeClassification getName
getRespawnType getSpawnPosition getTargetCount getTargetList getTimeToChangeFiendish
getType hasBosstiaryProgress hasSpawn hazard hazardCrit hazardDamageBoost
hazardDefenseBoost hazardDodge immune isChallenged isDead isEchoEmpowered isEchoWarden
isForgeable isFriend isIdle isInSpawnRange isMonster isOpponent isTarget removeFriend
removeTarget searchTarget selectTarget setBosstiaryProgress setEchoMarks setForgeStack
setIdle setMonsterForgeClassification setName setSpawnPosition setTimeToChangeFiendish
setType soulPit
]],
	MonsterSpell = [[
castSound impactSound setAttackValue setChance setCombatEffect setCombatLength
setCombatRadius setCombatShootEffect setCombatSpread setCombatType setCombatValue
setConditionDamage setConditionDuration setConditionSpeedChange setConditionTickInterval
setConditionType setInterval setNeedTarget setOutfitItem setOutfitMonster setRange
setScriptName setType
]],
	MonsterType = [[
BestiaryCharmsPoints BestiaryFirstUnlock BestiaryLocations BestiaryOccurrence
BestiarySecondUnlock BestiaryStars Bestiaryclass Bestiaryrace BestiarytoKill addAttack
addDefense addElement addHealing addLoot addReflect addSound addSummon addVoice armor
baseSpeed bossRace bossRaceId canPushCreatures canPushItems canSpawn canWalkOnEnergy
canWalkOnFire canWalkOnPoison changeTargetChance changeTargetSpeed combatImmunities
conditionImmunities corpseId critChance deathSound defense enemyFactions eventType
experience faction familiar getAttackList getCorpseId getCreatureEvents getDefenseList
getElementList getLoot getMonstersByBestiaryStars getMonstersByRace getSounds getSummonList
getTypeName getVoices health isAttackable isBlockable isConvinceable isForgeCreature
isHealthHidden isHostile isIllusionable isPreyExclusive isPreyable isPushable isRewardBoss
isSummonable light manaCost maxHealth maxSummons mitigation name nameDescription onAppear
onDisappear onMove onPlayerAttack onSay onSpawn onThink outfit race raceId registerEvent
respawnTypeIsUnderground respawnTypePeriod runHealth soundChance soundSpeedTicks
staticAttackChance strategiesTargetDamage strategiesTargetHealth strategiesTargetNearest
strategiesTargetRandom targetDistance targetPreferMaster targetPreferPlayer variant
yellChance yellSpeedTicks
]],
	Mount = [[
getClientId getId getName getSpeed
]],
	MoveEvent = [[
aid id level magicLevel onAddItem onDeEquip onEquip onRemoveItem onStepIn onStepOut
position premium register slot type uid vocation
]],
	NetworkMessage = [[
add16 add32 add64 add8 addByte addDouble addItem addPosition addString addU16 addU32 addU64
delete getByte getPosition getString getU16 getU32 getU64 getUnreadBytes reset sendToPlayer
skipBytes
]],
	Npc = [[
closeShopWindow follow getCurrency getDistanceTo getId getName getShopItem getSpeechBubble
isInTalkRange isInteractingWithPlayer isMerchant isNpc isPlayerInteractingOnTopic move
openShopWindow openShopWindowTable place removePlayerInteraction say sellItem setCurrency
setMasterPos setName setPlayerInteraction setSpeechBubble turn turnToCreature
]],
	NpcType = [[
addShopItem addSound addVoice baseSpeed canPushCreatures canPushItems canSpawn currency
eventType floorChange getCreatureEvents getSounds getVoices health isPushable light
maxHealth name nameDescription onAppear onBuyItem onCheckItem onCloseChannel onDisappear
onMove onSay onSellItem onThink outfit registerEvent respawnTypeIsUnderground
respawnTypePeriod soundChance soundSpeedTicks speechBubble walkInterval walkRadius
yellChance yellSpeedTicks
]],
	Party = [[
addInvite addMember disband getInviteeCount getInvitees getLeader getMemberCount getMembers
getUniqueVocationsCount isSharedExperienceActive isSharedExperienceEnabled removeInvite
removeMember setLeader setSharedExperience shareExperience
]],
	Player = [[
addAchievement addAchievementPoints addAnimusMastery addBadge addBestiaryKill addBlessing
addBlessingHistory addBosstiaryKill addCharmPoints addCustomOutfit addExperience
addFamiliar addForgeDustLevel addForgeDusts addItem addItemBatchToPaginedContainer
addItemEx addItemStash addMana addManaSpent addMapMark addMinorCharmEchoes addMoney
addMount addOfflineTrainingTime addOfflineTrainingTries addOutfit addOutfitAddon
addPremiumDays addPreyCards addSkillTries addSoul addTaskHuntingPoints addTibiaCoins
addTitle addTransferableCoins addWeaponExperience applyImbuementScroll avatarTimer
calculateFlatDamageHealing canCast canLearnSpell canReceiveLoot canUseDeathRedemption
changeName channelSay charmExpansion clearAllImbuements clearRaceIconOverlays
clearSpellCooldowns closeForge closeImbuementWindow createTransactionSummary fillHarmony
forgetSpell getAccountId getAccountType getAchievementPoints getBackpack getBankBalance
getBaseMagicLevel getBaseMaxHealth getBaseMaxMana getBaseXpGain getBestiaryKillCount
getBlessingCount getBossBonus getBosstiaryKills getBosstiaryLevel getCapacity
getCharmChance getCharmMonsterType getCharmTier getClient getContainerById getContainerId
getContainerIndex getDeathPenalty getDepotChest getDepotLocker getEffectiveSkillLevel
getExperience getFaction getFamiliarLooktype getFightMode getForgeCores getForgeDustLevel
getForgeDusts getForgeSlivers getFreeBackpackSlots getFreeCapacity getGrindingXpBoost
getGroup getGuid getGuild getGuildLevel getGuildNick getHarmony getHarmonyDamage
getHazardSystemPoints getHouse getIdleTime getInbox getInstantSpells getIp getItemById
getItemCount getKills getLastLoginSaved getLastLogout getLevel getLivestreamViewers
getLivestreamViewersCount getLootPouch getLoyaltyBonus getLoyaltyPoints getLoyaltyTitle
getMagicLevel getMagicShieldCapacityFlat getMagicShieldCapacityPercent getMana getManaSpent
getMapShader getMaxMana getMaxSoul getMoney getName getOfflineTrainingSkill
getOfflineTrainingTime getParty getPremiumDays getPreyCards getPreyExperiencePercentage
getPreyLootPercentage getPronoun getPvpMode getReservedCoins getReward getRewardList getSex
getSkillLevel getSkillPercent getSkillTries getSkullTime getSlotBossId getSlotItem getSoul
getSpellAim getStamina getStaminaXpBoost getStashCount getStashItemCount getStorageValue
getStoreInbox getTaskHuntingPoints getTibiaCoins getTitles getTown getTransferableCoins
getVipDays getVipTime getVirtue getVocation getVoucherXpBoost getWheelSpellAdditionalArea
getWheelSpellAdditionalDuration getWheelSpellAdditionalRange getWheelSpellAdditionalTarget
getXpBoostPercent getXpBoostTime hasAchievement hasAnimusMastery hasAttacked hasBlessing
hasCharacterInfoAccess hasChaseMode hasFamiliar hasGroupFlag hasLearnedSpell hasMount
hasOutfit hasSecureMode instantSkillWOD isLivestreamViewer isMonsterBestiaryUnlocked
isMonsterPrey isOffline isPlayer isPromoted isPzLocked isTraining isUIExhausted isVip
isXpBoostPaused kv learnSpell onThinkWheelOfDestiny openChannel openForge
openImbuementWindow openMarket openStash popupFYI preyThirdSlot refreshVisibleCreatureIcons
reloadData removeAchievement removeAchievementPoints removeAnimusMastery removeBlessing
removeCustomOutfit removeExperience removeFamiliar removeForgeDustLevel removeForgeDusts
removeGroupFlag removeIconBakragore removeItem removeMoney removeMount
removeOfflineTrainingTime removeOutfit removeOutfitAddon removePremiumDays
removePreyStamina removeReward removeStashItem removeTaskHuntingPoints removeTibiaCoins
removeTransferableAndTibiaCoins removeTransferableCoins resetCharmsBestiary resetOldCharms
revelationStageWOD save sendAmbientSoundEffect sendBlessStatus sendBosstiaryCooldownTimer
sendChannelMessage sendContainer sendCreatureAppear sendDoubleSoundEffect sendGameEvent
sendHouseWindow sendIconBakragore sendInventory sendLootStats
sendMultiOfflineTrainingDialog sendMusicSoundEffect sendOutfitWindow sendPrivateMessage
sendSingleSoundEffect sendSpellCooldown sendSpellGroupCooldown sendTextMessage sendTutorial
sendUpdateContainer setAccountType setBankBalance setBaseXpGain setBossPoints
setCalendarXpPercent setCapacity setCharacterInfoAccess setCurrentTitle setDailyReward
setEditHouse setFaction setFamiliarLooktype setForgeDusts setGhostMode setGrindingXpBoost
setGroup setGroupFlag setGuild setGuildLevel setGuildNick setHazardSystemPoints
setInspectFriends setKills setLevel setLivestreamViewers setLoyaltyBonus setLoyaltyTitle
setMagicLevel setMapShader setMaxMana setOfflineTrainingSkill setPronoun setRaceIconOverlay
setRemoveBossTime setSerene setSex setSkillLevel setSkullTime setSpecialContainersAvailable
setSpeed setStamina setStaminaXpBoost setStance setStorageValue setTown setTraining
setVirtue setVocation setVoucherXpBoost setXpBoostPercent setXpBoostTime showTextDialog
takeScreenshot taskHuntingThirdSlot unlockAllCharmRunes updateCharacterInfoAccess
updateConcoction updateFood updateKillTracker updateSupplyTracker updateUIExhausted
upgradeSpellsWOD wheelUnlockScroll
]],
	Position = [[
getDistance getPathTo getTile getZones isSightClear removeMagicEffect sendDistanceEffect
sendDoubleSoundEffect sendMagicEffect sendSingleSoundEffect toString
]],
	Result = [[
free getNumber getStream getString next
]],
	Shop = [[
addChildShop setBuyPrice setCount setId setIdFromName setNameItem setSellPrice
setStorageKey setStorageValue
]],
	Spdlog = [[
debug error info warn
]],
	Spell = [[
allowFarUse allowOnSelf blockWalls castSound charges checkFloor cooldown group
groupCooldown hasParams hasPlayerNameParam id impactSound isAggressive isBlocking
isBlockingWalls isEnabled isPremium isSelfTarget level magicLevel mana manaPercent
monkSpellType name needCasterTargetOrDirection needDirection needLearn needTarget
needWeapon onCastSpell range register runeId setPzLocked soul vocation words
]],
	TalkAction = [[
getDescription getGroupType getName groupType onSay register separator setDescription
]],
	Teleport = [[
getDestination setDestination
]],
	Tile = [[
addItem addItemEx getBottomCreature getBottomVisibleCreature getCreatureCount getCreatures
getDownItemCount getFieldItem getGround getHouse getItemById getItemByTopOrder
getItemByType getItemCount getItemCountById getItems getPosition getThing getThingCount
getThingIndex getTopCreature getTopDownItem getTopItemCount getTopTopItem
getTopVisibleCreature getTopVisibleThing hasFlag hasProperty isRestingArea queryAdd sweep
]],
	Town = [[
getId getName getTemplePosition
]],
	Variant = [[
getNumber getPosition getString
]],
	Vocation = [[
getAttackSpeed getBaseAttackSpeed getBaseId getBaseSpeed getCapacityGain getClientId
getDemotion getDescription getHealthGain getHealthGainAmount getHealthGainTicks getId
getManaGain getManaGainAmount getManaGainTicks getMaxSoul getName getPromotion
getRequiredManaSpent getRequiredSkillTries getSoulGainTicks
]],
	Weapon = [[
action ammoType attack breakChance charges damage decayTo defense duration element
extraElement health healthPercent hitChance id level magicLevel mana manaPercent
maxHitChance onUseWeapon premium range register shootType slotType soul transformDeEquipTo
transformEquipTo vocation wieldUnproperly
]],
	Webhook = [[
sendMessage
]],
	Zone = [[
addArea getAll getByName getByPosition getCreatures getItems getMonsters getName getNpcs
getPlayers getPositions getRemoveDestination refresh removeMonsters removeNpcs
removePlayers setMonsterVariant setRemoveDestination subtractArea
]],
	_G = [[
addEvent cleanMap createCombatArea createTable debugPrint doAddContainerItem
doAreaCombatCondition doAreaCombatDispel doAreaCombatHealth doAreaCombatMana
doChallengeCreature doPlayerAddItem doTargetCombatCondition doTargetCombatDispel
doTargetCombatHealth doTargetCombatMana getDepotId getFormattedTimeRemaining
getWaypointPositionByName getWorldLight getWorldTime getWorldUpTime isDepot isInWar
isMovable isType isValidUID rawgetmetatable reportError saveServer sendChannelMessage
sendGuildChannelMessage stopEvent systemTime
]],
	configKeys = [[

]],
	configManager = [[
getBoolean getFloat getNumber getString
]],
	db = [[
asyncQuery asyncStoreQuery escapeBlob escapeString lastInsertId query storeQuery
tableExists
]],
	kv = [[
get keys remove scoped set
]],
	logger = [[
debug error info trace warn
]],
	metrics = [[
addCounter
]],
}
