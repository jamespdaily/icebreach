#!/usr/bin/env python3
"""System Gateway: which rules primitives each card needs.

Usage: python3 -I mechanics.py <path to netrunner-cards-json/v2>
Checks the table against the published card data, then writes cards.csv
and prints the build-order numbers quoted in rules-model.md.
"""
import csv, glob, json, os, sys

PRIMITIVES = {
 # when an ability starts
 'T.install':'when installed','T.rez':'when rezzed','T.turn_begin':'when a turn begins','T.turn_end':'when a discard phase ends',
 'T.score':'when an agenda is scored','T.steal':'when an agenda is stolen','T.encounter':'when ice is encountered',
 'T.approach_server':'when the server is approached','T.run_success':'when a run is successful','T.run_end':'when a run ends',
 'T.breach':'when a breach begins','T.access':'when this card is accessed','T.trash_accessed':'when an accessed card is trashed',
 'T.tag':'when tags are taken','T.advance':'when a card is advanced','T.basic_draw':'when the basic draw action is taken','T.empty':'when a loaded card empties',
 # how a player uses it, and what they pay
 'A.click_action':'action costing a click','A.paid':'paid ability outside the action window','A.interface':'icebreaker interface ability',
 'A.mid_access':'ability used during an access','A.cost_counter':'pay with a hosted counter','A.cost_trash_self':'pay by trashing itself',
 'A.cost_rfg_self':'pay by removing itself from the game','A.cost_trash_hand':'pay by trashing cards from hand','A.cost_lose_click':'pay by losing a click',
 'A.subroutine':'subroutine',
 # what happens
 'E.gain_credits':'gain credits','E.lose_credits':'lose credits','E.draw':'draw','E.gain_clicks':'gain clicks','E.lose_clicks':'lose clicks',
 'E.damage':'net or meat damage','E.tag':'give tags','E.trash_card':'trash a chosen card','E.shuffle_into_deck':'shuffle cards into the deck',
 'E.search':'search the deck','E.reveal':'reveal','E.add_to_hand':'add a card to hand','E.install':'install by effect','E.rez':'rez by effect',
 'E.derez':'derez','E.swap_ice':'swap installed ice','E.run':'start a run','E.end_run':'end the run','E.jack_out':'offer a jack-out',
 'E.break_sub':'break subroutines','E.strength':'change strength for an encounter','E.place_counter':'place virus counters',
 'E.place_advancement':'place advancement counters (not advancing)','E.place_credits':'load or place credits on a card','E.take_credits':'take credits from a card',
 'E.extra_access':'raise the random access limit','E.replace':'replace an effect ("instead")','E.prohibit':'"cannot" effect',
 # how the pieces combine
 'C.may':'optional','C.modal':'choose between effects','C.nested_cost':'"unless" / "may pay" inside an effect','C.condition':'check the game state',
 'C.history':'check what happened earlier','C.count_value':'calculated amount','C.first_each_turn':'first time each turn','C.once_per_turn':'once per turn',
 'C.delayed':'creates a later trigger','C.lingering':'lasts for a run or turn','C.ignore_costs':'ignore all costs',
 # always on
 'S.mu':'more memory','S.hand_size':'larger maximum hand size','S.strength':'static strength','S.cost_mod':'changes a cost','S.advanceable':'can be advanced',
 'S.spend_hosted':'hosted credits can be spent','S.play_restriction':'play only if','S.install_on_ice':'installs only on ice','S.persistent':'survives its own trashing for the run',
}
BREAKER='A.interface E.break_sub E.strength'
LOADED='E.place_credits T.empty E.trash_card E.take_credits'
T={}
def c(ids,s): T[ids]=s.split()
c('rene_loup_arcemont_party_animal','T.trash_accessed C.first_each_turn E.gain_credits E.draw')
c('wildcat_strike','C.modal E.gain_credits E.draw')
c('carnivore','S.mu A.mid_access A.cost_trash_hand C.once_per_turn E.trash_card')
c('botulus','S.install_on_ice T.install T.turn_begin E.place_counter A.paid A.cost_counter E.break_sub')
c('buzzsaw',BREAKER); c('cleaver',BREAKER)
c('fermenter','T.install T.turn_begin E.place_counter A.click_action A.cost_trash_self E.gain_credits C.count_value')
c('leech','T.run_success E.place_counter A.paid A.cost_counter E.strength')
c('cookbook','T.install C.may E.place_counter')
c('zahya_sadeghi_versatile_smuggler','T.run_end C.may C.once_per_turn C.history C.count_value E.gain_credits')
c('mutual_favor','E.search E.reveal C.history C.may E.install E.add_to_hand')
c('tread_lightly','E.run C.lingering S.cost_mod')
c('docklands_pass','T.breach C.first_each_turn E.extra_access')
c('pennyshaver','S.mu T.run_success E.place_credits A.click_action E.take_credits')
c('carmen','S.cost_mod C.history '+BREAKER)
c('marjanah','S.cost_mod C.history '+BREAKER)
c('tranquilizer','S.install_on_ice T.install T.turn_begin E.place_counter C.condition E.derez')
c('red_team','T.install A.click_action E.run C.history T.run_success '+LOADED)
c('tao_salonga_telepresence_magician','T.score T.steal C.may E.swap_ice')
c('creative_commission','E.gain_credits E.lose_clicks'); c('vrcation','E.draw E.lose_clicks')
c('dzmz_optimizer','S.mu S.cost_mod C.first_each_turn')
c('pantograph','S.mu T.score T.steal E.gain_credits C.may E.install')
c('conduit','T.run_end C.may E.place_counter A.click_action E.run T.run_success C.delayed T.breach E.extra_access C.count_value')
c('echelon','S.strength C.count_value '+BREAKER); c('unity','C.count_value '+BREAKER)
c('telework_contract','T.install A.click_action C.once_per_turn '+LOADED)
c('jailbreak','E.run T.run_success E.draw C.delayed T.breach E.extra_access')
c('overclock','E.place_credits E.run S.spend_hosted C.lingering')
c('sure_gamble','E.gain_credits'); c('t400_memory_diamond','S.mu S.hand_size')
c('mayfly','C.delayed T.run_end E.trash_card '+BREAKER)
c('smartware_distributor','A.click_action E.place_credits T.turn_begin E.take_credits')
c('verbal_plasticity','T.basic_draw C.first_each_turn E.replace E.draw')
c('haas_bioroid_precision_design','S.hand_size T.score C.may E.add_to_hand')
c('luminal_transubstantiation','T.score E.gain_clicks E.prohibit C.lingering')
c('nico_campaign','T.rez T.turn_begin E.draw '+LOADED)
c('ansel_1_0','A.paid A.cost_lose_click E.break_sub A.subroutine E.trash_card C.may E.install E.prohibit C.lingering')
c('bran_1_0','A.paid A.cost_lose_click E.break_sub A.subroutine C.may E.install C.ignore_costs E.end_run')
c('seamless_launch','E.place_advancement C.history'); c('sprint','E.draw E.shuffle_into_deck')
c('manegarm_skunkworks','T.approach_server C.nested_cost E.end_run')
c('jinteki_restoring_humanity','T.turn_end C.condition E.gain_credits')
c('longevity_serum','T.score E.trash_card E.shuffle_into_deck')
c('urtica_cipher','S.advanceable T.access C.condition E.damage C.count_value')
c('diviner','A.subroutine E.damage C.condition E.end_run'); c('karuna','A.subroutine E.damage E.jack_out')
c('hansei_review','E.gain_credits E.trash_card'); c('neurospike','E.damage C.history C.count_value')
c('anoetic_void','T.approach_server C.nested_cost A.cost_trash_hand E.end_run')
c('nbn_reality_plus','T.tag C.first_each_turn C.modal E.gain_credits E.draw')
c('tomorrows_headline','T.score T.steal E.tag')
c('spin_doctor','T.rez E.draw A.paid A.cost_rfg_self E.shuffle_into_deck')
c('funhouse','T.encounter C.nested_cost E.end_run A.subroutine E.tag')
c('ping','T.rez C.condition E.tag A.subroutine E.end_run')
c('predictive_planogram','C.modal C.condition E.gain_credits E.draw')
c('public_trail','S.play_restriction C.history C.nested_cost E.tag')
c('amaze_amusements','S.persistent T.run_end C.history E.tag')
c('weyland_consortium_built_to_last','T.advance C.condition E.gain_credits')
c('above_the_law','T.score C.may E.trash_card')
c('clearinghouse','S.advanceable T.turn_begin C.may C.nested_cost A.cost_trash_self E.damage C.count_value')
c('ballista','A.subroutine C.modal E.trash_card E.end_run')
c('pharos','S.advanceable S.strength C.condition A.subroutine E.tag E.end_run')
c('government_subsidy','E.gain_credits'); c('retribution','S.play_restriction E.trash_card')
c('malapert_data_vault','T.score C.may E.search E.reveal E.add_to_hand')
c('offworld_office','T.score E.gain_credits'); c('orbital_superiority','T.score C.condition E.damage E.tag')
c('send_a_message','T.score T.steal C.may E.rez C.ignore_costs')
c('superconducting_hub','T.score C.may E.draw S.hand_size')
c('regolith_mining_license','T.rez A.click_action '+LOADED)
c('palisade','S.strength C.condition A.subroutine E.end_run'); c('tithe','A.subroutine E.damage E.gain_credits')
c('whitespace','A.subroutine E.lose_credits C.condition E.end_run'); c('hedge_fund','E.gain_credits')
c('the_catalyst_convention_breaker',''); c('the_syndicate_profit_over_principle','')

STARTER={'the_catalyst_convention_breaker':1,'tread_lightly':2,'creative_commission':2,'vrcation':2,'overclock':2,'jailbreak':3,'sure_gamble':3,
 'docklands_pass':1,'pennyshaver':1,'cleaver':2,'carmen':2,'unity':2,'mayfly':2,'red_team':1,'telework_contract':2,'smartware_distributor':2,'verbal_plasticity':1,
 'the_syndicate_profit_over_principle':1,'offworld_office':3,'send_a_message':2,'superconducting_hub':2,'nico_campaign':2,'urtica_cipher':2,'regolith_mining_license':2,
 'bran_1_0':2,'diviner':2,'karuna':2,'palisade':3,'tithe':2,'whitespace':2,'seamless_launch':2,'government_subsidy':2,'hedge_fund':3,'manegarm_skunkworks':1}
BOOSTER={'wildcat_strike':2,'mutual_favor':2,'dzmz_optimizer':2,'leech':2,'conduit':2,
 'orbital_superiority':2,'funhouse':2,'public_trail':2,'predictive_planogram':2,'retribution':1,'amaze_amusements':1}

def main(root):
    ids=set(); pos={}
    for f in glob.glob(os.path.join(root,'printings','*.json')):
        for p in json.load(open(f)):
            if p['card_set_id']=='system_gateway': ids.add(p['card_id']); pos[p['card_id']]=p['position']
    assert ids==set(T), ('table and card data differ', ids^set(T))
    assert set(STARTER)|set(BOOSTER)<=ids and not set(STARTER)&set(BOOSTER)
    used={p for v in T.values() for p in v}
    assert used==set(PRIMITIVES), ('primitive list differs', used^set(PRIMITIVES))
    card={i:json.load(open(os.path.join(root,'cards',i+'.json'))) for i in ids}
    side=lambda D,s:sum(n for i,n in D.items() if card[i]['side_id']==s and 'identity' not in card[i]['card_type_id'])
    assert (side(STARTER,'runner'),side(STARTER,'corp'))==(30,34)
    assert (side(BOOSTER,'runner'),side(BOOSTER,'corp'))==(10,10)
    # cross-check a few primitives against card text
    for prim,needle in {'E.damage':' damage','A.subroutine':'[subroutine]','S.mu':'[mu]','S.advanceable':'You can advance this','S.persistent':'ersistent','E.search':'earch ','E.end_run':'nd the run','S.hand_size':'maximum hand size'}.items():
        text={i for i in ids if needle in (card[i].get('text') or '')}
        table={i for i in ids if prim in T[i]}
        assert text==table,(prim,text^table)
    stage=lambda i:1 if i in STARTER else 2 if i in BOOSTER else 3
    here=os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here,'cards.csv'),'w',newline='') as f:
        w=csv.writer(f); w.writerow(['number','card','side','type','stage','starter_copies','booster_copies','primitives'])
        for i in sorted(ids,key=pos.get):
            w.writerow([pos[i],card[i]['title'],card[i]['side_id'],card[i]['card_type_id'],stage(i),STARTER.get(i,0),BOOSTER.get(i,0),' '.join(T[i])])
    have=set()
    for s,name in ((1,'starter decks'),(2,'booster cards'),(3,'rest of the set')):
        cards=[i for i in ids if stage(i)==s]; need={p for i in cards for p in T[i]}
        free=sorted(card[i]['title'] for i in cards if s>1 and set(T[i])<=have)
        print(f'stage {s} {name}: {len(cards)} cards, {len(need-have)} new primitives: {sorted(need-have)}')
        if s>1: print(f'   {len(free)} need nothing new: {free}')
        have|=need
    print(len(PRIMITIVES),'primitives,',len(ids),'cards: table matches the card data')
if __name__=='__main__': main(sys.argv[1])
